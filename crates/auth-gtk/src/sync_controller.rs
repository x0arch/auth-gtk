use auth_core::Database;
use auth_sync::{ProtonApiClient, SyncClientError, SyncEngine, SyncError};
use gtk4::{gio, gio::prelude::*, glib};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

const POLL_INTERVAL: Duration = Duration::from_secs(15);
const HOLD_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_AUTO_RESYNCS: u8 = 2;

#[derive(Clone, Default)]
pub struct SyncStatus {
    pub connected: bool,
    pub busy: bool,
    pub email: String,
    pub error: Option<String>,
}

impl SyncStatus {
    pub fn enabled(&self) -> bool {
        self.connected || self.busy
    }
}

enum Command {
    Login(bool),
    Sync(u64),
    Disconnect,
    Shutdown,
}

struct Event {
    status: SyncStatus,
    updated: bool,
    metadata_changed: bool,
    completed_sync_gen: u64,
}

pub struct SyncController {
    pub status: RefCell<SyncStatus>,
    tx: mpsc::Sender<Command>,
    cancel: Arc<AtomicBool>,
    status_listeners: RefCell<Vec<Box<dyn Fn(&SyncStatus)>>>,
    metadata_listeners: RefCell<Vec<Box<dyn Fn(&SyncStatus)>>>,
    app: Rc<RefCell<Option<gio::Application>>>,
    hold_guard: Rc<RefCell<Option<gio::ApplicationHoldGuard>>>,
    hold_timeout: Rc<RefCell<Option<glib::SourceId>>>,
    requested_sync_gen: Rc<Cell<u64>>,
}

fn acquire_hold(
    app: &Rc<RefCell<Option<gio::Application>>>,
    hold_guard: &Rc<RefCell<Option<gio::ApplicationHoldGuard>>>,
    hold_timeout: &Rc<RefCell<Option<glib::SourceId>>>,
) {
    let Some(app) = app.borrow().clone() else {
        return;
    };
    if hold_guard.borrow().is_none() {
        *hold_guard.borrow_mut() = Some(app.hold());
    }
    if let Some(id) = hold_timeout.borrow_mut().take() {
        id.remove();
    }
    let guard_slot = hold_guard.clone();
    let timeout_slot = hold_timeout.clone();
    let id = glib::timeout_add_local_once(HOLD_TIMEOUT, move || {
        timeout_slot.borrow_mut().take();
        guard_slot.borrow_mut().take();
    });
    *hold_timeout.borrow_mut() = Some(id);
}

fn release_hold(
    hold_guard: &Rc<RefCell<Option<gio::ApplicationHoldGuard>>>,
    hold_timeout: &Rc<RefCell<Option<glib::SourceId>>>,
) {
    if let Some(id) = hold_timeout.borrow_mut().take() {
        id.remove();
    }
    hold_guard.borrow_mut().take();
}

impl SyncController {
    pub fn new(db: Database, key: zeroize::Zeroizing<Vec<u8>>, on_updated: impl Fn() + 'static) -> Rc<Self> {
        let (tx, rx) = mpsc::channel();
        let (events, receive) = async_channel::unbounded::<Event>();
        let cancel = Arc::new(AtomicBool::new(false));
        let has_saved_session = db
            .get_setting("sync_session")
            .ok()
            .flatten()
            .is_some_and(|s| !s.is_empty());
        let app = Rc::new(RefCell::new(None));
        let hold_guard = Rc::new(RefCell::new(None));
        let hold_timeout = Rc::new(RefCell::new(None));
        let requested_sync_gen = Rc::new(Cell::new(0u64));
        let last_seen_sync_gen = Cell::new(0u64);

        let controller = Rc::new(Self {
            status: RefCell::new(SyncStatus {
                connected: has_saved_session,
                ..Default::default()
            }),
            tx,
            cancel: cancel.clone(),
            status_listeners: RefCell::new(Vec::new()),
            metadata_listeners: RefCell::new(Vec::new()),
            app: app.clone(),
            hold_guard: hold_guard.clone(),
            hold_timeout: hold_timeout.clone(),
            requested_sync_gen: requested_sync_gen.clone(),
        });
        let weak = Rc::downgrade(&controller);
        glib::spawn_future_local(async move {
            while let Ok(event) = receive.recv().await {
                if event.completed_sync_gen > last_seen_sync_gen.get() {
                    last_seen_sync_gen.set(event.completed_sync_gen);
                }
                let pending_requested = event.status.connected
                    && requested_sync_gen.get() > last_seen_sync_gen.get();
                if event.status.busy || pending_requested {
                    acquire_hold(&app, &hold_guard, &hold_timeout);
                } else {
                    release_hold(&hold_guard, &hold_timeout);
                }

                let Some(controller) = weak.upgrade() else {
                    if !event.status.busy && !pending_requested {
                        break;
                    }
                    continue;
                };
                *controller.status.borrow_mut() = event.status.clone();
                for listener in controller.status_listeners.borrow().iter() {
                    listener(&event.status);
                }
                if event.updated {
                    on_updated();
                } else if event.metadata_changed {
                    for listener in controller.metadata_listeners.borrow().iter() {
                        listener(&event.status);
                    }
                }
            }
            release_hold(&hold_guard, &hold_timeout);
        });
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("sync runtime");
            let mut engine = match SyncEngine::restore(db.clone(), key.clone()) {
                Ok(engine) => engine,
                Err(e) => {
                    log::error!("Failed to restore sync session: {e}");
                    let _ = events.send_blocking(Event {
                        status: SyncStatus {
                            error: Some(e.to_string()),
                            ..Default::default()
                        },
                        updated: false,
                        metadata_changed: false,
                        completed_sync_gen: 0,
                    });
                    None
                }
            };
            let mut initial = true;
            let mut auto_resyncs: u8 = 0;
            let mut consecutive_poll_errors: u8 = 0;
            let mut pending_resync_gen: Option<u64> = None;
            loop {
                let cmd = if initial {
                    initial = false;
                    Command::Sync(0)
                } else if let Some(g) = pending_resync_gen.take() {
                    Command::Sync(g)
                } else {
                    match rx.recv_timeout(POLL_INTERVAL) {
                        Ok(cmd) => {
                            auto_resyncs = 0;
                            cmd
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            auto_resyncs = 0;
                            Command::Sync(0)
                        }
                        Err(_) => break,
                    }
                };
                let mut run_cmd = cmd;
                let mut max_sync_gen = match run_cmd {
                    Command::Sync(g) => g,
                    _ => 0,
                };
                if matches!(run_cmd, Command::Sync(_)) {
                    while let Ok(pending) = rx.try_recv() {
                        match pending {
                            Command::Sync(g) => {
                                max_sync_gen = max_sync_gen.max(g);
                            } // Coalesce multiple syncs
                            other => {
                                run_cmd = other;
                                break;
                            }
                        }
                    }
                }
                if matches!(run_cmd, Command::Shutdown) {
                    drop(engine);
                    break;
                }
                let connected = engine.is_some();
                let email = engine
                    .as_ref()
                    .and_then(|e| e.client.session.as_ref())
                    .map(|s| s.email.clone())
                    .unwrap_or_default();
                if matches!(run_cmd, Command::Sync(_)) && !connected {
                    if max_sync_gen > 0 {
                        let _ = events.send_blocking(Event {
                            status: SyncStatus {
                                connected: false,
                                busy: false,
                                email: String::new(),
                                error: None,
                            },
                            updated: false,
                            metadata_changed: false,
                            completed_sync_gen: max_sync_gen,
                        });
                    }
                    continue;
                }
                let show_busy = !matches!(run_cmd, Command::Sync(_)) || !connected;
                if show_busy {
                    let _ = events.send_blocking(Event {
                        status: SyncStatus {
                            connected,
                            busy: true,
                            email: email.clone(),
                            error: None,
                        },
                        updated: false,
                        metadata_changed: false,
                        completed_sync_gen: 0,
                    });
                }
                let (updated, metadata_changed, error): (bool, bool, Option<String>) = match run_cmd
                {
                    Command::Login(signup) => {
                        consecutive_poll_errors = 0;
                        if connected {
                            (false, false, None)
                        } else {
                            let res = (|| {
                                let state = uuid::Uuid::new_v4().to_string();
                                let url = format!(
                                    "https://account.proton.me/authorize?app=proton-authenticator&state={state}&independent=0&prompt=login&promptBypass=sso&promptType=default&pt=default&pv=3&t={}{}",
                                    if signup { "2" } else { "3" },
                                    if signup { "&plan=free" } else { "" }
                                );
                                let Some(fragment) = login(&url, &state, &cancel)? else {
                                    return Ok(false);
                                };
                                if cancel.load(Ordering::Relaxed) {
                                    return Ok(false);
                                }
                                let mut client = ProtonApiClient::default();
                                runtime
                                    .block_on(client.consume_fork(&fragment, &state))
                                    .map_err(|e| e.to_string())?;
                                let mut next = SyncEngine::new(client, db.clone(), key.clone());
                                next.persist().map_err(|e| e.to_string())?;
                                let result = runtime
                                    .block_on(next.connect())
                                    .map_err(|e| e.to_string());
                                engine = Some(next);
                                result?;
                                Ok(true)
                            })();
                            match res {
                                Ok(upd) => (upd, upd, None),
                                Err(e) => {
                                    log::error!("Proton sign-in error: {e}");
                                    if matches!(run_cmd, Command::Shutdown) {
                    drop(engine);
                    break;
                }
                let connected = engine.is_some();
                                    (connected, connected, Some(e))
                                }
                            }
                        }
                    }
                    Command::Sync(_) => {
                        let is_background_poll = max_sync_gen == 0;
                        let res = runtime.block_on(engine.as_mut().unwrap().sync_all());
                        match res {
                            Ok(outcome) => {
                                let surfaced_error = if let Some(err) = outcome.error {
                                    if is_background_poll {
                                        consecutive_poll_errors =
                                            consecutive_poll_errors.saturating_add(1);
                                        log::warn!(
                                            "Background sync error ({consecutive_poll_errors}): {err}"
                                        );
                                        if consecutive_poll_errors >= 2 {
                                            Some(err)
                                        } else {
                                            None
                                        }
                                    } else {
                                        consecutive_poll_errors = 0;
                                        log::error!("Sync error: {err}");
                                        Some(err)
                                    }
                                } else {
                                    consecutive_poll_errors = 0;
                                    None
                                };
                                if outcome.needs_resync && auto_resyncs < MAX_AUTO_RESYNCS {
                                    auto_resyncs += 1;
                                    pending_resync_gen = Some(max_sync_gen);
                                } else {
                                    auto_resyncs = 0;
                                }
                                (outcome.ui_changed, outcome.changed, surfaced_error)
                            }
                            Err(e) => {
                                auto_resyncs = 0;
                                let is_unauthorized = matches!(
                                    e,
                                    SyncError::Client(SyncClientError::Unauthorized)
                                );
                                let surfaced_error = if is_background_poll && !is_unauthorized {
                                    consecutive_poll_errors =
                                        consecutive_poll_errors.saturating_add(1);
                                    log::warn!(
                                        "Background sync error ({consecutive_poll_errors}): {e}"
                                    );
                                    if consecutive_poll_errors >= 2 {
                                        Some(e.to_string())
                                    } else {
                                        None
                                    }
                                } else {
                                    consecutive_poll_errors = 0;
                                    log::error!("Sync error: {e}");
                                    Some(e.to_string())
                                };
                                (false, false, surfaced_error)
                            }
                        }
                    }
                    Command::Disconnect => {
                        auto_resyncs = 0;
                        consecutive_poll_errors = 0;
                        pending_resync_gen = None;
                        // Keep local codes, detach only their server metadata.
                        let result = db.clear_sync().map(|_| true).map_err(|e| e.to_string());
                        if result.is_ok() {
                            engine = None;
                        }
                        match result {
                            Ok(upd) => (upd, upd, None),
                            Err(e) => {
                                log::error!("Disconnect error: {e}");
                                (false, false, Some(e))
                            }
                        }
                    }
                    Command::Shutdown => break,
                };
                if matches!(run_cmd, Command::Shutdown) {
                    drop(engine);
                    break;
                }
                let connected = engine.is_some();
                let email = engine
                    .as_ref()
                    .and_then(|e| e.client.session.as_ref())
                    .map(|s| s.email.clone())
                    .unwrap_or_default();
                let will_resync = pending_resync_gen.is_some() && connected;
                let _ = events.send_blocking(Event {
                    status: SyncStatus {
                        connected,
                        busy: will_resync && show_busy,
                        email,
                        error,
                    },
                    updated,
                    metadata_changed,
                    completed_sync_gen: if will_resync { 0 } else { max_sync_gen },
                });
            }
        });
        controller
    }

    pub fn attach_app(&self, app: gio::Application) {
        *self.app.borrow_mut() = Some(app);
    }

    pub fn on_status_change(&self, f: impl Fn(&SyncStatus) + 'static) {
        self.status_listeners.borrow_mut().push(Box::new(f));
    }

    pub fn on_metadata_change(&self, f: impl Fn(&SyncStatus) + 'static) {
        self.metadata_listeners.borrow_mut().push(Box::new(f));
    }

    pub fn login(&self, signup: bool) {
        if self.status.borrow().busy {
            return;
        }
        self.cancel.store(false, Ordering::Relaxed);
        let mut status = self.status.borrow_mut();
        status.busy = true;
        status.error = None;
        if self.tx.send(Command::Login(signup)).is_err() {
            status.busy = false;
            status.error =
                Some("Could not start sign-in. Restart Authenticator and try again.".into());
        }
    }

    pub fn sync(&self) {
        let sync_gen = self.requested_sync_gen.get().wrapping_add(1).max(1);
        self.requested_sync_gen.set(sync_gen);
        if self.status.borrow().connected {
            acquire_hold(&self.app, &self.hold_guard, &self.hold_timeout);
        }
        if self.tx.send(Command::Sync(sync_gen)).is_err() {
            release_hold(&self.hold_guard, &self.hold_timeout);
        }
    }

    pub fn cancel_login(&self) {
        if !self.status.borrow().connected {
            self.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn disconnect(&self) {
        let _ = self.tx.send(Command::Disconnect);
    }

    pub fn shutdown(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        release_hold(&self.hold_guard, &self.hold_timeout);
        let _ = self.tx.send(Command::Shutdown);
    }
}

impl Drop for SyncController {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
fn login(url:&str,state:&str,cancel:&AtomicBool)->Result<Option<String>,String>{
    use std::io::Read;
    let mut child=std::process::Command::new("python3")
        .args(["-I","-c",include_str!("../resources/login.py"),url,state])
        .env("WEBKIT_DISABLE_DMABUF_RENDERER","1")
        .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null())
        .spawn().map_err(|_|"Cannot open Proton sign-in (Python GTK/WebKit is required)".to_string())?;
    loop {
        if cancel.load(Ordering::Relaxed){let _=child.kill();let _=child.wait();return Ok(None);}
        if let Some(status)=child.try_wait().map_err(|e|e.to_string())?{
            if status.code()==Some(2){return Ok(None);}
            if status.code()==Some(3){return Err("Could not load Proton sign-in. Check your connection and try again.".into());}
            if !status.success(){return Err("Could not open Proton sign-in. GTK/WebKit is required.".into());}
            let mut out=String::new();child.stdout.take().unwrap().take(32768).read_to_string(&mut out).map_err(|e|e.to_string())?;
            if out.trim().is_empty(){return Err("Proton sign-in returned no session. Try again.".into());}
            return Ok(Some(out.trim().to_owned()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

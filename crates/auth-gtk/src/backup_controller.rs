use auth_core::Database;
use gtk4::{gio, glib, prelude::*};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn start(
    window: &libadwaita::ApplicationWindow,
    db: Database,
    key: zeroize::Zeroizing<Vec<u8>>,
    toast: &libadwaita::ToastOverlay,
) -> Arc<AtomicBool> {
    let weak_window = window.downgrade();
    let weak_toast = toast.downgrade();
    let busy = Rc::new(Cell::new(false));
    let stopped = Arc::new(AtomicBool::new(false));
    let stopped_flag = stopped.clone();
    let check = Rc::new(move || {
        if stopped_flag.load(Ordering::Relaxed)
            || weak_window
                .upgrade()
                .is_none_or(|w| w.has_css_class("app-locked"))
        {
            return glib::ControlFlow::Break;
        }
        if busy.replace(true) {
            return glib::ControlFlow::Continue;
        }
        let db = db.clone();
        let key = key.clone();
        let busy = busy.clone();
        let toast = weak_toast.clone();
        glib::spawn_future_local(async move {
            let result =
                gio::spawn_blocking(move || auth_core::daily_backups::run_due(&db, &key, now()))
                    .await;
            busy.set(false);
            if let Ok(Err(error)) = result {
                log::error!("Automatic backup failed: {error}");
                if let Some(toast) = toast.upgrade() {
                    toast.add_toast(libadwaita::Toast::new(
                        "Automatic backup failed. Check backup settings.",
                    ));
                }
            }
        });
        glib::ControlFlow::Continue
    });
    let initial = check.clone();
    glib::idle_add_local_once(move || {
        let _ = initial();
    });
    glib::timeout_add_local(Duration::from_secs(60), move || check());
    stopped
}

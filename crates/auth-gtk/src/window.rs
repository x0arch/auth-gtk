use crate::item_dialog::{ItemDialog, ItemDialogResult};
use crate::item_row::ItemRow;
use crate::preferences_dialog::PreferencesDialog;
use crate::sync_controller::SyncController;
use auth_core::Database;
use gtk4::gdk::Display;
use gtk4::gio;
use gtk4::gio::prelude::*;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Box, Button, FlowBox, Orientation, ScrolledWindow, SelectionMode};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Appearance {
    hide_codes: bool,
    animate_codes: bool,
    boxed_codes: bool,
}

impl Appearance {
    fn from_db(db: &Database) -> Self {
        Self {
            hide_codes: db.get_setting("hide_codes").ok().flatten().as_deref() == Some("true"),
            animate_codes: db.get_setting("animate_codes").ok().flatten().as_deref()
                != Some("false"),
            boxed_codes: db.get_setting("digit_style").ok().flatten().as_deref() == Some("boxed"),
        }
    }
}

pub struct MainWindow {
    pub window: adw::ApplicationWindow,
    db: Database,
    storage_key: Rc<RefCell<Option<Zeroizing<Vec<u8>>>>>,
    sync: Rc<SyncController>,
    rows: Rc<RefCell<Vec<ItemRow>>>,
    flow_box: FlowBox,
    toast_overlay: adw::ToastOverlay,
    copy_toast: adw::Toast,
    drag: Rc<crate::grid_drag::GridDrag>,
    appearance: Rc<Cell<Appearance>>,
    clipboard_guard: Rc<ClipboardGuard>,
}

#[derive(Default)]
struct ClipboardGuard {
    generation: Cell<u64>,
    timer: RefCell<Option<glib::SourceId>>,
    last_code: RefCell<Option<Zeroizing<String>>>,
}

impl ClipboardGuard {
    fn copy_code(self: &Rc<Self>, display: &Display, code: &str) {
        if let Some(id) = self.timer.borrow_mut().take() {
            id.remove();
        }
        let token = self.generation.get().wrapping_add(1);
        self.generation.set(token);
        drop(self.last_code.borrow_mut().take());
        *self.last_code.borrow_mut() = Some(Zeroizing::new(code.to_owned()));
        let clipboard = display.clipboard();
        clipboard.set_text(code);

        let weak = Rc::downgrade(self);
        let expected = Zeroizing::new(code.to_owned());
        let id = glib::timeout_add_local_once(std::time::Duration::from_secs(30), move || {
            let Some(guard) = weak.upgrade() else {
                return;
            };
            guard.timer.borrow_mut().take();
            if guard.generation.get() != token {
                return;
            }
            let clipboard_inner = clipboard.clone();
            let expected_inner = expected.clone();
            let weak_after = Rc::downgrade(&guard);
            clipboard.read_text_async(None::<&gio::Cancellable>, move |res| {
                if let Ok(Some(current)) = res {
                    if current.as_str() == expected_inner.as_str() {
                        clipboard_inner.set_text("");
                    }
                }
                if let Some(guard) = weak_after.upgrade() {
                    if guard.generation.get() == token {
                        guard.last_code.borrow_mut().take();
                    }
                }
            });
        });
        *self.timer.borrow_mut() = Some(id);
    }

    fn clear_on_lock(&self) {
        if let Some(id) = self.timer.borrow_mut().take() {
            id.remove();
        }
        let token = self.generation.get().wrapping_add(1);
        self.generation.set(token);
        if let Some(expected) = self.last_code.borrow_mut().take() {
            if let Some(display) = Display::default() {
                let clipboard = display.clipboard();
                let clipboard_inner = clipboard.clone();
                clipboard.read_text_async(None::<&gio::Cancellable>, move |res| {
                    if let Ok(Some(current)) = res {
                        if current.as_str() == expected.as_str() {
                            clipboard_inner.set_text("");
                        }
                    }
                });
            }
        }
    }
}

// AdwDialogHost consumes close-request before ordinary window signal handlers.
// Observe only the main window's WM request. Escape and sheet buttons never
// emit this signal, and file chooser windows must keep their usual behavior.
fn close_with_dialogs() {
    use glib::{gobject_ffi as ffi, translate::IntoGlib};
    unsafe extern "C" fn on_close(
        _: *mut ffi::GSignalInvocationHint,
        _: u32,
        args: *const ffi::GValue,
        _: glib::ffi::gpointer,
    ) -> glib::ffi::gboolean {
        // The first GValue in an emission is always the emitting instance.
        let instance = unsafe { &*args.cast::<glib::Value>() };
        if let Ok(window) = instance.get::<adw::ApplicationWindow>()
            && window.has_css_class("main-app-window")
            && window.visible_dialog().is_some()
        {
            glib::idle_add_local_once(move || window.destroy());
        }
        glib::ffi::GTRUE
    }
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| unsafe {
        let signal = ffi::g_signal_lookup(c"close-request".as_ptr(), gtk4::Window::static_type().into_glib());
        ffi::g_signal_add_emission_hook(signal, 0, Some(on_close), std::ptr::null_mut(), None);
    });
}

// Compile the GL pipelines for a moving card and a translucent sheet once.
// On a cold NVIDIA context the first animated frame otherwise stalls for
// hundreds of milliseconds. Only synthetic content goes into this tiny texture.
fn prepare_renderer(window: &adw::ApplicationWindow) {
    use gtk4::{
        gdk,
        graphene::{Point, Rect},
        gsk,
    };
    let Some(renderer) = window.renderer() else {
        return;
    };
    if renderer.is::<gsk::CairoRenderer>() {
        return;
    }
    // A fractional offset keeps the rectangular clip from becoming a scissor.
    let clip = Rect::new(0.25, 0.25, 48., 48.);
    let rect = Rect::new(-4., -4., 42., 42.);
    let shape = gsk::RoundedRect::from_rect(rect, 10.);
    let snapshot = gtk4::Snapshot::new();
    let color = gdk::RGBA::new(0.3, 0.3, 0.3, 0.7);
    let tex = gdk::Texture::from_resource("/io/github/x0arch/AuthGtk/cog.svg");
    let layout = window.create_pango_layout(Some("Next"));
    snapshot.append_color(&gdk::RGBA::WHITE, &rect);
    snapshot.push_opacity(0.5);
    snapshot.append_color(&color, &rect);
    snapshot.append_texture(&tex, &rect);
    snapshot.pop();
    for rounded in [true, false] {
        snapshot.save();
        if rounded {
            snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(clip, 12.));
        } else {
            snapshot.push_clip(&clip);
        }
        snapshot.append_color(&color, &rect);
        snapshot.save();
        snapshot.translate(&Point::new(-4., -4.));
        snapshot.append_layout(&layout, &color);
        snapshot.restore();
        snapshot.append_outset_shadow(&shape, &color, 0., 4., 0., 6.);
        snapshot.push_rounded_clip(&shape);
        snapshot.append_color(&color, &rect);
        snapshot.pop();
        snapshot.append_border(&shape, &[1.; 4], &[color; 4]);
        if !rounded {
            snapshot.append_linear_gradient(
                &rect,
                &Point::new(0., 0.),
                &Point::new(0., 40.),
                &[
                    gsk::ColorStop::new(0., color),
                    gsk::ColorStop::new(1., gdk::RGBA::WHITE),
                ],
            );
        }
        snapshot.append_texture(&tex, &rect);
        // The timer ring contributes a Cairo texture.
        let _ = snapshot.append_cairo(&rect).paint();
        snapshot.pop();
        snapshot.restore();
        snapshot.translate(&Point::new(52., 0.));
    }
    if let Some(node) = snapshot.to_node() {
        let _ = renderer.render_texture(&node, Some(&Rect::new(-10., -10., 120., 68.)));
    }
}

impl MainWindow {
    pub fn new(app: &adw::Application, db: Database, storage_key: Zeroizing<Vec<u8>>) -> Self {
        Self::with_keyring(app, db, storage_key, auth_core::KeyringAdapter::default())
    }

    pub fn with_keyring(
        app: &adw::Application,
        db: Database,
        storage_key: Zeroizing<Vec<u8>>,
        keyring: auth_core::KeyringAdapter,
    ) -> Self {
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Orbit")
            .default_width(1080)
            .default_height(720)
            .build();
        Self::in_window(app, &window, db, storage_key, keyring)
    }

    /// Install the unlocked view without replacing its native window/surface.
    pub fn in_window(
        app: &adw::Application,
        window: &adw::ApplicationWindow,
        db: Database,
        storage_key: Zeroizing<Vec<u8>>,
        keyring: auth_core::KeyringAdapter,
    ) -> Self {
        let window = window.clone();
        close_with_dialogs();
        if window.is_realized() {
            prepare_renderer(&window);
        } else {
            window.connect_realize(prepare_renderer);
        }
        window.add_css_class("main-app-window");

        let toast_overlay = adw::ToastOverlay::new();
        // Reuse one toast across all cards so copying updates the visible message
        // and restarts its timeout instead of queuing stale confirmations.
        let copy_toast = adw::Toast::builder()
            .title("One-time code copied")
            .priority(adw::ToastPriority::High)
            .build();
        let toolbar_view = adw::ToolbarView::new();

        let (header_bar, add_btn, search_entry) = crate::navbar::build();
        crate::navbar::install_type_to_search(&window, &search_entry);
        toolbar_view.add_top_bar(&header_bar);

        // Responsive card grid (up to 3 columns at default width)
        let scrolled = ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vscrollbar_policy(gtk4::PolicyType::Automatic)
            .build();
        scrolled.add_css_class("proton-scroll-area");

        let flow_box = FlowBox::new();
        flow_box.set_valign(Align::Start);
        flow_box.set_selection_mode(SelectionMode::None);
        flow_box.set_homogeneous(true);
        flow_box.set_row_spacing(9);
        flow_box.set_column_spacing(12);
        flow_box.set_max_children_per_line(1);
        flow_box.set_min_children_per_line(1);
        flow_box.add_css_class("proton-grid");

        scrolled.set_child(Some(&flow_box));
        let empty_state = crate::empty_state::EmptyState::new(&scrolled);
        empty_state.update(0, false);
        let create = add_btn.clone();
        empty_state
            .create
            .connect_clicked(move |_| create.emit_clicked());
        toolbar_view.set_content(Some(&empty_state.container));
        let drag_overlay = gtk4::Overlay::new();
        drag_overlay.set_child(Some(&toolbar_view));
        toast_overlay.set_child(Some(&drag_overlay));
        window.set_content(Some(&toast_overlay));

        let weak_sync_window = window.downgrade();
        let sync = SyncController::new(db.clone(), storage_key.clone(), move || {
            if let Some(w) = weak_sync_window.upgrade() {
                let _ = gtk4::prelude::WidgetExt::activate_action(&w, "win.reload-items", None);
            }
        });
        if let Some(app_instance) = window.application() {
            sync.attach_app(app_instance.upcast::<gio::Application>());
        }

        let act_sync = gio::SimpleAction::new("sync", None);
        let sync_for_action = sync.clone();
        let sync_window_weak = window.downgrade();
        act_sync.connect_activate(move |_, _| {
            if let Some(w) = sync_window_weak.upgrade() {
                if w.has_css_class("app-locked") {
                    return;
                }
            }
            sync_for_action.sync();
        });
        window.add_action(&act_sync);
        app.set_accels_for_action("win.sync", &["F5", "<Primary>r"]);

        let act_sync_status = act_sync.downgrade();
        let weak_status_window = window.downgrade();
        sync.on_status_change(move |status| {
            let Some(act_sync_status) = act_sync_status.upgrade() else {
                return;
            };
            let is_locked = weak_status_window
                .upgrade()
                .is_some_and(|w| w.has_css_class("app-locked"));
            act_sync_status.set_enabled(status.connected && !is_locked);
        });
        act_sync.set_enabled(sync.status.borrow().connected);

        let active_key = Rc::new(RefCell::new(Some(storage_key.clone())));
        let clipboard_guard = Rc::new(ClipboardGuard::default());
        let rows: Rc<RefCell<Vec<ItemRow>>> = Rc::new(RefCell::new(Vec::new()));
        {
            let meta_db = db.clone();
            let meta_key = active_key.clone();
            let meta_rows = Rc::downgrade(&rows);
            let status_rows = Rc::downgrade(&rows);
            sync.on_status_change(move |status| {
                if let Some(rows) = status_rows.upgrade() {
                    for row in rows.borrow().iter() {
                        row.update_sync_indicator(status.enabled());
                    }
                }
            });
            sync.on_metadata_change(move |status| {
                let Some(key) = meta_key.borrow().clone() else {
                    return;
                };
                let Some(rows) = meta_rows.upgrade() else {
                    return;
                };
                for row in rows.borrow().iter() {
                    let id = row.item.borrow().id().to_owned();
                    if let Ok(Some(fresh)) = meta_db.get_item(&id, &key) {
                        let mut current = row.item.borrow_mut();
                        current.sync_metadata = fresh.sync_metadata;
                        current.local_modify_time = fresh.local_modify_time;
                        drop(current);
                        row.update_sync_indicator(status.enabled());
                    }
                }
            });
        }
        let drag = crate::grid_drag::GridDrag::new(db.clone(), &rows, &flow_box, &toast_overlay);
        let appearance = Rc::new(Cell::new(Appearance::from_db(&db)));
        let search_query = Rc::new(RefCell::new(String::new()));

        let win = Self {
            window: window.clone(),
            db: db.clone(),
            storage_key: active_key.clone(),
            sync: sync.clone(),
            rows: rows.clone(),
            flow_box: flow_box.clone(),
            toast_overlay: toast_overlay.clone(),
            copy_toast: copy_toast.clone(),
            drag: drag.clone(),
            appearance: appearance.clone(),
            clipboard_guard: clipboard_guard.clone(),
        };

        let update_empty = gio::SimpleAction::new("update-empty-state", None);
        let empty = empty_state.clone();
        let empty_rows = rows.clone();
        let empty_query = search_query.clone();
        update_empty.connect_activate(move |_, _| {
            let rows = empty_rows.borrow();
            let query = empty_query.borrow();
            empty.update(
                rows.len(),
                rows.iter().any(|row| row.matches_normalized_query(&query)),
            );
        });
        window.add_action(&update_empty);
        let import_window = window.downgrade();
        let import_db = db.clone();
        let import_key = active_key.clone();
        let import_sync = sync.clone();
        let import_error = empty_state.error.clone();
        empty_state.import.connect_clicked(move |button| {
            let Some(window) = import_window.upgrade() else {
                return;
            };
            let Some(key) = import_key.borrow().clone() else {
                return;
            };
            let updated_window = window.downgrade();
            let sync_after_import = import_sync.clone();
            let menu = crate::import_dialog::menu(
                &window,
                import_db.clone(),
                key,
                Rc::new(move || {
                    if let Some(window) = updated_window.upgrade() {
                        let _ = gtk4::prelude::WidgetExt::activate_action(
                            &window,
                            "win.reload-items",
                            None,
                        );
                    }
                    sync_after_import.sync();
                }),
                &import_error,
            );
            menu.set_halign(Align::Center);
            menu.set_position(gtk4::PositionType::Top);
            menu.set_parent(button);
            menu.connect_closed(|menu| menu.unparent());
            menu.popup();
        });

        let reload = gio::SimpleAction::new("reload-items", None);
        let reload_win = Self {
            window: window.clone(),
            db: db.clone(),
            storage_key: active_key.clone(),
            sync: sync.clone(),
            rows: rows.clone(),
            flow_box: flow_box.clone(),
            toast_overlay: toast_overlay.clone(),
            copy_toast: copy_toast.clone(),
            drag: drag.clone(),
            appearance: appearance.clone(),
            clipboard_guard: clipboard_guard.clone(),
        };
        reload.connect_activate(move |_, _| {
            reload_win.drag.cancel();
            while let Some(child) = reload_win.flow_box.first_child() {
                reload_win.flow_box.remove(&child);
            }
            reload_win.rows.borrow_mut().clear();
            reload_win.load_items();
        });
        window.add_action(&reload);

        // Load persisted items from SQLite
        win.load_items();

        search_entry.grab_focus();
        let update_columns = {
            let grid_resize = flow_box.clone();
            let last_columns = Cell::new(0u32);
            Rc::new(move |w: &adw::ApplicationWindow| {
                let width = (w.width() - 48).max(0);
                let columns = if width >= 2400 {
                    5
                } else if width >= 1800 {
                    4
                } else if width >= 1200 {
                    3
                } else if width >= 600 {
                    2
                } else {
                    1
                };
                if last_columns.replace(columns) != columns {
                    grid_resize.set_min_children_per_line(1);
                    grid_resize.set_max_children_per_line(columns);
                    grid_resize.set_min_children_per_line(columns);
                }
            })
        };
        let column_update_queued = Rc::new(Cell::new(false));
        let schedule_columns_update = {
            let update_columns = update_columns.clone();
            let queued = column_update_queued.clone();
            let weak_window = window.downgrade();
            Rc::new(move || {
                if queued.replace(true) {
                    return;
                }
                let update_columns = update_columns.clone();
                let queued = queued.clone();
                let weak_window = weak_window.clone();
                glib::idle_add_local_once(move || {
                    queued.set(false);
                    if let Some(w) = weak_window.upgrade() {
                        update_columns(&w);
                    }
                });
            })
        };
        let attach_surface_layout = {
            let schedule = schedule_columns_update.clone();
            let attached = Cell::new(false);
            Rc::new(move |w: &adw::ApplicationWindow| {
                if attached.get() {
                    return;
                }
                if let Some(surface) = w.surface() {
                    attached.set(true);
                    let schedule = schedule.clone();
                    surface.connect_layout(move |_, _, _| {
                        schedule();
                    });
                }
            })
        };
        {
            let attach = attach_surface_layout.clone();
            window.connect_realize(move |w| {
                attach(w);
            });
            attach_surface_layout(&window);
        }
        {
            let schedule = schedule_columns_update.clone();
            window.connect_default_width_notify(move |_| schedule());
        }
        {
            let schedule = schedule_columns_update.clone();
            window.connect_maximized_notify(move |_| schedule());
        }
        {
            let schedule = schedule_columns_update.clone();
            window.connect_fullscreened_notify(move |_| schedule());
        }
        if window.width() > 0 {
            update_columns(&window);
        }

        // Native FlowBox filter hides the entire FlowBoxChild so empty frames are not left behind
        let filter_query = search_query.clone();
        flow_box.set_filter_func(move |child| {
            let query = filter_query.borrow();
            child
                .child()
                .and_downcast::<crate::animated_card::AnimatedCard>()
                .is_none_or(|card| card.filter_and_highlight(&query))
        });

        let flow_ref_filter = flow_box.clone();
        let empty_search_window = window.downgrade();
        let search_drag = drag.clone();
        let changed_query = search_query;
        search_entry.connect_changed(move |entry| {
            let query = entry.text().trim().to_lowercase();
            if *changed_query.borrow() == query {
                return;
            }
            search_drag.cancel();
            *changed_query.borrow_mut() = query;
            flow_ref_filter.invalidate_filter();
            if let Some(window) = empty_search_window.upgrade() {
                let _ = gtk4::prelude::WidgetExt::activate_action(
                    &window,
                    "win.update-empty-state",
                    None,
                );
            }
        });

        // Search is focused explicitly; typing inside a dialog never changes it.
        let focus_search = gio::SimpleAction::new("search", None);
        let search_focus = search_entry.clone();
        focus_search.connect_activate(move |_, _| {
            search_focus.grab_focus();
        });
        window.add_action(&focus_search);
        app.set_accels_for_action("win.search", &["<Primary>f"]);

        // Handle the "+ Add" action
        let parent_for_add = window.clone();
        let db_add = db.clone();
        let key_add = active_key.clone();
        let sync_add = sync.clone();
        let toast_add = toast_overlay.clone();
        let copy_toast_add = copy_toast.clone();
        let rows_add = rows.clone();
        let flow_add = flow_box.clone();
        let drag_add = drag.clone();
        let appearance_add = appearance.clone();
        let clipboard_add = clipboard_guard.clone();

        add_btn.connect_clicked(move |_| {
            let db_inner = db_add.clone();
            let key_slot = key_add.clone();
            let sync_inner = sync_add.clone();
            let toast_inner = toast_add.clone();
            let copy_toast_inner = copy_toast_add.clone();
            let rows_inner = rows_add.clone();
            let flow_inner = flow_add.clone();
            let parent_inner = parent_for_add.clone();
            let drag_inner = drag_add.clone();
            let appearance_inner = appearance_add.get();
            let clipboard_inner = clipboard_add.clone();

            ItemDialog::new_create(&parent_for_add, move |result| match result {
                ItemDialogResult::Save(mut item) => {
                    let Some(key_inner) = key_slot.borrow().clone() else {
                        return;
                    };
                    item.sort_order = rows_inner
                        .borrow()
                        .iter()
                        .map(|row| row.item.borrow().sort_order)
                        .max()
                        .unwrap_or(-1)
                        + 1;
                    if let Err(e) = db_inner.insert_item(&item, &key_inner) {
                        log::error!("Failed to save item: {}", e);
                        return;
                    }

                    let row = ItemRow::new(item);
                    row.update_sync_indicator(sync_inner.status.borrow().enabled());
                    Self::apply_row_appearance(&row, appearance_inner);
                    Self::attach_row_events(
                        &row,
                        &parent_inner,
                        &db_inner,
                        &key_slot,
                        &sync_inner,
                        &toast_inner,
                        &copy_toast_inner,
                        &rows_inner,
                        &clipboard_inner,
                    );
                    flow_inner.append(&row.container);
                    drag_inner.attach(&row);

                    let dur = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default();
                    row.refresh_at(dur);

                    rows_inner.borrow_mut().push(row);
                    flow_inner.invalidate_sort();
                    flow_inner.invalidate_filter();
                    let _ = gtk4::prelude::WidgetExt::activate_action(
                        &parent_inner,
                        "win.update-empty-state",
                        None,
                    );
                    sync_inner.sync();
                    toast_inner.add_toast(adw::Toast::new("Code added"));
                }
            });
        });

        // Settings action
        let act_settings = gio::SimpleAction::new("settings", None);
        app.set_accels_for_action("win.settings", &["<Primary>comma"]);
        let parent_set = window.clone();
        let db_st = db.clone();
        let key_st = active_key.clone();

        let sync_settings = sync.clone();
        let rows_appearance = rows.clone();
        let db_appearance = db.clone();
        let appearance_settings = appearance.clone();
        let settings_keyring = keyring.clone();
        act_settings.connect_activate(move |_, _| {
            let Some(key) = key_st.borrow().clone() else {
                return;
            };
            let parent = parent_set.clone();
            let parent_for_load = parent.clone();
            let sync_after_import = sync_settings.clone();
            let rows_appearance = rows_appearance.clone();
            let db_appearance = db_appearance.clone();
            let appearance_changed = appearance_settings.clone();

            PreferencesDialog::show(
                &parent,
                db_st.clone(),
                key,
                sync_settings.clone(),
                settings_keyring.clone(),
                move || {
                    let _ = gtk4::prelude::WidgetExt::activate_action(
                        &parent_for_load,
                        "win.reload-items",
                        None,
                    );
                    sync_after_import.sync();
                },
                move || {
                    let next = Appearance::from_db(&db_appearance);
                    appearance_changed.set(next);
                    for row in rows_appearance.borrow().iter() {
                        Self::apply_row_appearance(row, next);
                    }
                },
            );
        });
        window.add_action(&act_settings);

        let timer_source: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let backup_stopped =
            crate::backup_controller::start(&window, db.clone(), storage_key, &toast_overlay);

        let lock = gio::SimpleAction::new("lock", None);
        let lock_app = app.clone();
        let lock_window = window.downgrade();
        let lock_db = db.clone();
        let lock_keyring = keyring.clone();
        let lock_toast = toast_overlay.clone();
        let lock_drag = drag.clone();
        let lock_settings = act_settings.clone();
        let lock_sync = act_sync.clone();
        let sync_for_lock = sync.clone();
        let lock_rows = Rc::downgrade(&rows);
        let lock_flow = flow_box.downgrade();
        let lock_key = active_key.clone();
        let lock_timer = timer_source.clone();
        let lock_backup_stopped = backup_stopped.clone();
        let lock_clipboard = clipboard_guard.clone();
        lock.connect_activate(move |_, _| {
            let Some(window) = lock_window.upgrade() else {
                return;
            };
            if window.has_css_class("app-locked") || window.visible_dialog().is_some() {
                return;
            }
            let components = match auth_core::app_lock::prepare_unlock(&lock_db, &lock_keyring) {
                Ok(Some(components)) => components,
                Ok(None) => {
                    lock_toast.add_toast(adw::Toast::new(
                        "Set an app password in Settings to lock Authenticator",
                    ));
                    return;
                }
                Err(error) => {
                    log::error!("Could not prepare app lock: {error}");
                    lock_toast.add_toast(adw::Toast::new(
                        "Could not prepare app lock. Check your system keyring and try again.",
                    ));
                    return;
                }
            };
            lock_drag.cancel();
            window.add_css_class("app-locked");
            lock_settings.set_enabled(false);
            lock_sync.set_enabled(false);
            if let Some(id) = lock_timer.borrow_mut().take() {
                id.remove();
            }
            lock_backup_stopped.store(true, std::sync::atomic::Ordering::Relaxed);
            sync_for_lock.shutdown();
            lock_clipboard.clear_on_lock();
            *lock_key.borrow_mut() = None;
            if let Some(rows) = lock_rows.upgrade() {
                for row in rows.borrow().iter() {
                    row.scrub();
                }
                rows.borrow_mut().clear();
            }
            if let Some(flow) = lock_flow.upgrade() {
                while let Some(child) = flow.first_child() {
                    flow.remove(&child);
                }
            }
            let weak = window.downgrade();
            let app_unlock = lock_app.clone();
            let db_unlock = lock_db.clone();
            let keyring_unlock = lock_keyring.clone();
            let unlock =
                crate::unlock_view::UnlockView::new(lock_db.clone(), components, move |key| {
                    if let Some(window) = weak.upgrade() {
                        window.remove_css_class("app-locked");
                        MainWindow::in_window(
                            &app_unlock,
                            &window,
                            db_unlock.clone(),
                            key,
                            keyring_unlock.clone(),
                        );
                    }
                });
            window.set_content(Some(&unlock.container));
        });
        window.add_action(&lock);
        app.set_accels_for_action("win.lock", &["<Primary>l"]);

        // Refresh countdowns and codes on a 200ms timer only while the window is mapped.
        let start_timer = {
            let timer_source = timer_source.clone();
            let rows_timer = Rc::downgrade(&rows);
            let weak_window = window.downgrade();
            Rc::new(move || {
                if timer_source.borrow().is_some() {
                    return;
                }
                let source_slot = timer_source.clone();
                let rows_timer = rows_timer.clone();
                let weak_window = weak_window.clone();
                let id = glib::timeout_add_local(
                    std::time::Duration::from_millis(200),
                    move || {
                        let (Some(w), Some(rows)) = (weak_window.upgrade(), rows_timer.upgrade())
                        else {
                            source_slot.borrow_mut().take();
                            return glib::ControlFlow::Break;
                        };
                        if !w.is_mapped() {
                            source_slot.borrow_mut().take();
                            return glib::ControlFlow::Break;
                        }
                        if !w.has_css_class("app-locked") {
                            let dur = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .unwrap_or_default();
                            for row in rows.borrow().iter() {
                                row.refresh_at(dur);
                            }
                        }
                        glib::ControlFlow::Continue
                    },
                );
                *timer_source.borrow_mut() = Some(id);
            })
        };

        // Refresh before showing an unmapped/hidden window again; do not wait
        // for the first timer tick to replace an expired code.
        let mapped_rows = Rc::downgrade(&rows);
        let mapped_start_timer = start_timer.clone();
        let mapped_attach_layout = attach_surface_layout;
        let mapped_update_columns = update_columns;
        let mapped_schedule_columns = schedule_columns_update;
        window.connect_map(move |w| {
            mapped_attach_layout(w);
            mapped_update_columns(w);
            mapped_schedule_columns();
            if let Some(rows) = mapped_rows.upgrade() {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default();
                for row in rows.borrow().iter() {
                    row.refresh_at(now);
                }
            }
            mapped_start_timer();
        });

        let unmap_timer = timer_source.clone();
        window.connect_unmap(move |_| {
            if let Some(id) = unmap_timer.borrow_mut().take() {
                id.remove();
            }
        });

        if window.is_mapped() {
            start_timer();
        }

        // Sync automatically when window receives focus (throttled to at most once per 3 seconds).
        let last_focus_sync = Rc::new(Cell::new(std::time::Instant::now()));
        let sync_focus = sync.clone();
        window.connect_is_active_notify(move |w| {
            if w.is_active() && w.is_mapped() && !w.has_css_class("app-locked") {
                if !sync_focus.status.borrow().connected {
                    return;
                }
                let now = std::time::Instant::now();
                if now.duration_since(last_focus_sync.get()) >= std::time::Duration::from_secs(3) {
                    last_focus_sync.set(now);
                    sync_focus.sync();
                }
            }
        });

        // Retain the controller while the window lives.
        window.connect_destroy(move |_| {
            if let Some(id) = timer_source.borrow_mut().take() {
                id.remove();
            }
            sync.cancel_login();
        });

        win
    }

    fn attach_row_events(
        row: &ItemRow,
        parent: &adw::ApplicationWindow,
        db: &Database,
        storage_key: &Rc<RefCell<Option<Zeroizing<Vec<u8>>>>>,
        sync: &Rc<SyncController>,
        toast: &adw::ToastOverlay,
        copy_toast: &adw::Toast,
        rows: &Rc<RefCell<Vec<ItemRow>>>,
        clipboard_guard: &Rc<ClipboardGuard>,
    ) {
        // Keep Next inside the card so dragging can start anywhere.
        let gesture = gtk4::GestureClick::new();
        gesture.set_button(gtk4::gdk::BUTTON_PRIMARY);
        let copy_rows = Rc::downgrade(rows);
        let copy_id = row.item.borrow().id().to_owned();
        let toast_clone = toast.clone();
        let current_copy_toast = copy_toast.clone();
        let current_clipboard = clipboard_guard.clone();

        gesture.connect_released(move |_, n_press, x, y| {
            if n_press == 1 {
                let Some(rows) = copy_rows.upgrade() else {
                    return;
                };
                let rows = rows.borrow();
                let Some(row) = rows.iter().find(|row| row.item.borrow().id() == copy_id) else {
                    return;
                };
                if !row.refresh_at(
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default(),
                ) {
                    return;
                }
                let next = row.next_box.compute_bounds(&row.container).is_some_and(|bounds| {
                    bounds.contains_point(&gtk4::graphene::Point::new(x as f32, y as f32))
                });
                let (code, message) = if next {
                    (row.raw_next_code.borrow(), "Next code copied")
                } else {
                    (row.raw_code.borrow(), "One-time code copied")
                };
                if code.is_empty() {
                    return;
                }
                if let Some(display) = Display::default() {
                    current_clipboard.copy_code(&display, &code);
                    current_copy_toast.set_title(message);
                    toast_clone.add_toast(current_copy_toast.clone());
                }
            }
        });
        row.container.add_controller(gesture);

        // Secondary click: Edit / Delete context menu
        let gesture_menu = gtk4::GestureClick::new();
        gesture_menu.set_button(gtk4::gdk::BUTTON_SECONDARY);

        let parent_weak = parent.downgrade();
        let row_id = row.item.borrow().id().to_string();
        let db_c = db.clone();
        let key_c = storage_key.clone();
        let sync_c = sync.clone();
        let toast_c = toast.clone();
        let rows_c = Rc::downgrade(rows);

        gesture_menu.connect_pressed(move |_g, _n_press, x, y| {
            if let Some(p) = parent_weak.upgrade() {
                let Some(rows_c) = rows_c.upgrade() else {
                    return;
                };
                let Some(row_ref) = rows_c
                    .borrow()
                    .iter()
                    .find(|row| row.item.borrow().id() == row_id)
                    .cloned()
                else {
                    return;
                };
                let popover = gtk4::Popover::new();
                popover.set_parent(&row_ref.container);
                popover.set_has_arrow(false);
                popover.set_halign(Align::Start);
                popover.set_position(gtk4::PositionType::Bottom);
                popover.add_css_class("proton-context-menu");
                popover.connect_closed(|p| p.unparent());
                popover.set_pointing_to(Some(&gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));

                let menu_box = Box::new(Orientation::Vertical, 0);

                let edit_btn = Button::builder()
                    .label("Edit")
                    .has_frame(false)
                    .halign(Align::Fill)
                    .build();
                if let Some(label) = edit_btn.child().and_downcast::<gtk4::Label>() {
                    label.set_xalign(0.);
                }

                let delete_btn = Button::builder()
                    .label("Delete")
                    .has_frame(false)
                    .halign(Align::Fill)
                    .build();
                if let Some(label) = delete_btn.child().and_downcast::<gtk4::Label>() {
                    label.set_xalign(0.);
                }

                menu_box.append(&edit_btn);
                menu_box.append(&delete_btn);
                popover.set_child(Some(&menu_box));

                let popover_weak = popover.downgrade();
                let p_edit = p.clone();
                let db_edit = db_c.clone();
                let key_edit = key_c.clone();
                let sync_edit = sync_c.clone();
                let toast_edit = toast_c.clone();
                let row_edit_ref = row_ref.clone();

                edit_btn.connect_clicked(move |_| {
                    if let Some(pop) = popover_weak.upgrade() {
                        pop.popdown();
                    }
                    let Some(key_snapshot) = key_edit.borrow().clone() else {
                        return;
                    };
                    let db_inner = db_edit.clone();
                    let key_slot = key_edit.clone();
                    let sync_inner = sync_edit.clone();
                    let toast_inner = toast_edit.clone();
                    let r_inner = row_edit_ref.clone();
                    let updated_window = p_edit.downgrade();
                    let edit_id = row_edit_ref.item.borrow().id().to_owned();
                    let item_edit = db_edit
                        .get_item(&edit_id, &key_snapshot)
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| row_edit_ref.item.borrow().clone());

                    ItemDialog::new_edit(&p_edit, item_edit, move |res| match res {
                        ItemDialogResult::Save(mut updated) => {
                            let Some(key_inner) = key_slot.borrow().clone() else {
                                return;
                            };
                            // Re-read latest sync metadata so a Push finishing while the dialog
                            // was open cannot be overwritten with stale None/old revision.
                            if let Ok(Some(latest)) = db_inner.get_item(updated.id(), &key_inner) {
                                updated.sort_order = latest.sort_order;
                                updated.sync_metadata = latest.sync_metadata.map(|mut meta| {
                                    meta.state = auth_core::SyncState::PendingSync;
                                    meta
                                });
                            }
                            if let Err(e) = db_inner.update_item(&updated, &key_inner) {
                                log::error!("Failed to update item: {}", e);
                                return;
                            }
                            *r_inner.item.borrow_mut() = updated;
                            r_inner.refresh_labels();
                            r_inner.update_sync_indicator(sync_inner.status.borrow().enabled());
                            if let Some(child) = r_inner.container.parent() {
                                if let Some(flow) = child.parent().and_downcast::<FlowBox>() {
                                    flow.invalidate_filter();
                                }
                            }
                            if let Some(window) = updated_window.upgrade() {
                                let _ = gtk4::prelude::WidgetExt::activate_action(
                                    &window,
                                    "win.update-empty-state",
                                    None,
                                );
                            }
                            sync_inner.sync();
                            toast_inner.add_toast(adw::Toast::new("Code updated"));
                        }
                    });
                });

                let popover_weak_del = popover.downgrade();
                let p_del = p.clone();
                let item_id = row_ref.item.borrow().id().to_string();
                let delete_storage_key = key_c.clone();
                let db_del = db_c.clone();
                let sync_del = sync_c.clone();
                let toast_del = toast_c.clone();
                let rows_del = rows_c.clone();
                let container_del = row_ref.container.clone();
                let delete_caption = {
                    let item = row_ref.item.borrow();
                    if item.payload.issuer.is_empty() {
                        item.payload.name.clone()
                    } else {
                        format!("{} - {}", item.payload.issuer, item.payload.name)
                    }
                };

                delete_btn.connect_clicked(move |_| {
                    if let Some(pop) = popover_weak_del.upgrade() {
                        pop.popdown();
                    }
                    let (alert, content) =
                        crate::controls::modal(&format!("Delete \"{delete_caption}\""), 320);
                    alert.add_css_class("delete-dialog");
                    let header = alert
                        .child()
                        .unwrap()
                        .first_child()
                        .unwrap()
                        .downcast::<Box>()
                        .unwrap();
                    header.set_margin_start(24);
                    header.set_margin_end(24);
                    header.set_margin_top(24);
                    header.set_margin_bottom(12);
                    if let Some(title) = header.first_child() {
                        title.set_margin_top(0);
                    }
                    if let Some(close) = header.last_child() {
                        header.remove(&close);
                    }
                    content.set_margin_start(24);
                    content.set_margin_end(24);
                    content.set_margin_bottom(24);
                    let message =
                        gtk4::Label::new(Some("Once deleted, this code cannot be recovered."));
                    message.set_wrap(true);
                    message.set_xalign(0.);
                    message.set_margin_bottom(16);
                    content.append(&message);
                    let error = crate::controls::error_label();
                    content.append(&error);
                    let confirm = Button::builder()
                        .label("Confirm")
                        .hexpand(true)
                        .css_classes(["proton-danger-btn"])
                        .build();
                    let cancel = Button::builder()
                        .label("Cancel")
                        .hexpand(true)
                        .css_classes(["proton-outline-btn"])
                        .build();
                    confirm.set_cursor_from_name(Some("pointer"));
                    cancel.set_cursor_from_name(Some("pointer"));
                    content.append(&confirm);
                    content.append(&cancel);
                    let weak_alert = alert.downgrade();
                    cancel.connect_clicked(move |_| {
                        if let Some(alert) = weak_alert.upgrade() {
                            alert.close();
                        }
                    });

                    let db_del_inner = db_del.clone();
                    let sync_del_inner = sync_del.clone();
                    let toast_del_inner = toast_del.clone();
                    let rows_del_inner = rows_del.clone();
                    let cont_del_inner = container_del.clone();
                    let id_inner = item_id.clone();
                    let delete_storage_key = delete_storage_key.clone();
                    let empty_window = p_del.downgrade();

                    let weak_alert = alert.downgrade();
                    confirm.connect_clicked(move |_| {
                        let deleted = (|| {
                            let key = delete_storage_key
                                .borrow()
                                .clone()
                                .ok_or(auth_core::DbError::LockPoisoned)?;
                            if let Some(mut item) =
                                db_del_inner.get_item(&id_inner, &key)?
                            {
                                if let Some(meta) = item.sync_metadata.as_mut() {
                                    meta.state = auth_core::SyncState::PendingToDelete;
                                    return db_del_inner.update_item(&item, &key);
                                }
                            }
                            db_del_inner.delete_item(&id_inner)
                        })();
                        if let Err(e) = deleted {
                            log::error!("Failed to delete: {}", e);
                            crate::controls::show_error(&error, "Could not delete this code");
                            return;
                        }
                        if let Some(child) =
                            cont_del_inner.parent().and_downcast::<gtk4::FlowBoxChild>()
                        {
                            if let Some(flow) = child.parent().and_downcast::<gtk4::FlowBox>() {
                                flow.remove(&child);
                            }
                        }
                        rows_del_inner
                            .borrow_mut()
                            .retain(|r| r.item.borrow().id() != id_inner);
                        if let Some(window) = empty_window.upgrade() {
                            let _ = gtk4::prelude::WidgetExt::activate_action(
                                &window,
                                "win.update-empty-state",
                                None,
                            );
                        }
                        sync_del_inner.sync();
                        toast_del_inner.add_toast(adw::Toast::new("Code deleted"));
                        if let Some(alert) = weak_alert.upgrade() {
                            alert.close();
                        }
                    });

                    crate::controls::present_modal(&alert, &p_del);
                });

                popover.popup();
            }
        });
        row.container.add_controller(gesture_menu);
    }

    pub fn load_items(&self) {
        let Some(key) = self.storage_key.borrow().clone() else {
            return;
        };
        match self.db.list_items(&key) {
            Ok(items) => {
                let appearance = Appearance::from_db(&self.db);
                self.appearance.set(appearance);
                let dur = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default();

                for item in items.into_iter().filter(|item| {
                    item.sync_metadata
                        .as_ref()
                        .map(|m| m.state != auth_core::SyncState::PendingToDelete)
                        .unwrap_or(true)
                }) {
                    let row = ItemRow::new(item);
                    row.update_sync_indicator(self.sync.status.borrow().enabled());
                    Self::apply_row_appearance(&row, appearance);
                    Self::attach_row_events(
                        &row,
                        &self.window,
                        &self.db,
                        &self.storage_key,
                        &self.sync,
                        &self.toast_overlay,
                        &self.copy_toast,
                        &self.rows,
                        &self.clipboard_guard,
                    );
                    self.flow_box.append(&row.container);
                    self.drag.attach(&row);

                    row.refresh_at(dur);

                    self.rows.borrow_mut().push(row);
                }
                self.flow_box.invalidate_sort();
                self.flow_box.invalidate_filter();
                let _ = gtk4::prelude::WidgetExt::activate_action(
                    &self.window,
                    "win.update-empty-state",
                    None,
                );
            }
            Err(e) => {
                log::error!("Failed to load items from DB: {}", e);
            }
        }
    }

    fn apply_row_appearance(row: &ItemRow, appearance: Appearance) {
        row.set_appearance(
            appearance.hide_codes,
            appearance.animate_codes,
            appearance.boxed_codes,
        );
    }
}

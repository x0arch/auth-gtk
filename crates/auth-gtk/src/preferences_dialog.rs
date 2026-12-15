use auth_core::{BackupError, BackupManager, Database, KeyringAdapter};
use gtk4::{
    Align, Box, Button, FileChooserAction, Label, Orientation, Switch, Window, gio, glib, prelude::*,
};
use libadwaita::{self as adw, prelude::*};
use std::{cell::Cell, path::PathBuf, rc::Rc};
use zeroize::Zeroizing;

use crate::{controls, password_dialog, sync_modal::ProtonSyncModal};

pub struct PreferencesDialog;

fn root_window(widget: &impl IsA<gtk4::Widget>) -> Option<Window> {
    widget.root().and_downcast::<Window>()
}

fn setting(db: &Database, key: &str, default: &str) -> String {
    db.get_setting(key)
        .ok()
        .flatten()
        .unwrap_or_else(|| default.into())
}

fn backup_subtitle(db: &Database) -> String {
    let retention = "Only the last 5 daily backups are kept.";
    let last = setting(db, "last_backup_epoch", "")
        .parse::<i64>()
        .ok()
        .and_then(|epoch| glib::DateTime::from_unix_local(epoch).ok())
        .and_then(|date| date.format("%x %H:%M").ok());
    match last {
        Some(date) => format!("Last backup: {date}.\n{retention}"),
        None => retention.into(),
    }
}

fn bind_toggle(
    switch: &Switch,
    db: Database,
    key: &'static str,
    error: &Label,
    changed: Rc<dyn Fn()>,
) {
    let error = error.clone();
    switch.connect_state_set(move |switch, state| {
        match db.set_setting(key, if state { "true" } else { "false" }) {
            Ok(()) => {
                error.set_visible(false);
                changed();
                glib::Propagation::Proceed
            }
            Err(_) => {
                controls::show_error(&error, "Could not save this setting");
                switch.set_active(switch.state());
                glib::Propagation::Stop
            }
        }
    });
}

fn bind_select(
    select: &gtk4::DropDown,
    db: Database,
    key: &'static str,
    values: &'static [&'static str],
    error: &Label,
    changed: Rc<dyn Fn()>,
) {
    let confirmed = Cell::new(select.selected());
    let error = error.clone();
    select.connect_selected_notify(move |select| {
        let index = select.selected();
        if index == confirmed.get() {
            return;
        }
        let Some(value) = values.get(index as usize) else {
            return;
        };
        match db.set_setting(key, value) {
            Ok(()) => {
                confirmed.set(index);
                error.set_visible(false);
                changed();
            }
            Err(_) => {
                controls::show_error(&error, "Could not save this setting");
                select.set_selected(confirmed.get());
            }
        }
    });
}

impl PreferencesDialog {
    pub fn show<W: IsA<gtk4::Widget>>(
        parent: &W,
        db: Database,
        storage_key: Zeroizing<Vec<u8>>,
        sync: Rc<crate::sync_controller::SyncController>,
        keyring: KeyringAdapter,
        on_data_imported: impl Fn() + 'static,
        on_appearance_changed: impl Fn() + 'static,
    ) {
        let (dialog, content) = controls::modal("Settings", 480);
        dialog.add_css_class("settings-dialog");
        content.set_spacing(20);
        let error = controls::error_label();
        let changed: Rc<dyn Fn()> = Rc::new(on_appearance_changed);
        let imported: Rc<dyn Fn()> = Rc::new(on_data_imported);

        let (security, rows) = controls::section("Security");
        let sync_switch = Switch::new();
        sync_switch.set_active(sync.status.borrow().connected);
        sync_switch.set_cursor_from_name(Some("pointer"));
        let sync_control = gtk4::Overlay::new();
        sync_control.add_css_class("sync-toggle");
        sync_control.set_child(Some(&sync_switch));
        let sync_spinner = gtk4::Spinner::new();
        sync_spinner.set_size_request(16, 16);
        sync_spinner.set_halign(Align::End);
        sync_spinner.set_valign(Align::Center);
        sync_spinner.set_margin_end(4);
        sync_spinner.set_can_target(false);
        sync_spinner.set_visible(false);
        sync_control.add_overlay(&sync_spinner);
        let sync_dialog = dialog.downgrade();
        let sync_toggle = sync.clone();
        let updating_sync = Rc::new(Cell::new(false));
        let sync_prompt_open = Rc::new(Cell::new(false));
        let prompt_open = sync_prompt_open.clone();
        let syncing_switch = updating_sync.clone();
        sync_switch.connect_state_set(move |switch, state| {
            if syncing_switch.get() || state == sync_toggle.status.borrow().connected {
                return glib::Propagation::Proceed;
            }
            if sync_toggle.status.borrow().busy || prompt_open.get() {
                return glib::Propagation::Stop;
            }
            if state {
                if let Some(dialog) = sync_dialog.upgrade() {
                    prompt_open.set(true);
                    switch.set_state(true);
                    let prompt = ProtonSyncModal::show(&dialog, sync_toggle.clone());
                    let prompt_open = prompt_open.clone();
                    prompt.connect_closed(move |_| prompt_open.set(false));
                }
            } else {
                sync_toggle.disconnect();
            }
            glib::Propagation::Stop
        });
        let sync_subtitle = Label::new(None);
        sync_subtitle.set_visible(false);
        let weak_switch = sync_switch.downgrade();
        let weak_spinner = sync_spinner.downgrade();
        let weak_subtitle = sync_subtitle.downgrade();
        let sync_timer: Rc<std::cell::RefCell<Option<glib::SourceId>>> =
            Rc::new(std::cell::RefCell::new(None));
        let timer_slot = sync_timer.clone();
        let id = glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
            let (Some(switch), Some(subtitle), Some(spinner)) = (
                weak_switch.upgrade(),
                weak_subtitle.upgrade(),
                weak_spinner.upgrade(),
            ) else {
                timer_slot.borrow_mut().take();
                return glib::ControlFlow::Break;
            };
            let state = sync.status.borrow();
            updating_sync.set(true);
            let active = state.connected || state.busy || sync_prompt_open.get();
            // Even setting the same active value cancels GtkSwitch's current
            // animation. Leave it alone between actual status changes.
            if switch.state() != active {
                switch.set_state(active);
            }
            if switch.is_active() != active {
                switch.set_active(active);
            }
            updating_sync.set(false);
            switch.set_sensitive(!state.busy);
            spinner.set_visible(state.busy);
            spinner.set_spinning(state.busy);
            if state.busy {
                switch.add_css_class("sync-loading");
            } else {
                switch.remove_css_class("sync-loading");
            }
            let message = if state.busy {
                "Connecting…"
            } else if let Some(error) = &state.error {
                error
            } else {
                &state.email
            };
            if subtitle.text() != message {
                subtitle.set_text(message);
            }
            subtitle.set_visible(!message.is_empty());
            glib::ControlFlow::Continue
        });
        *sync_timer.borrow_mut() = Some(id);
        dialog.connect_closed(move |_| {
            if let Some(id) = sync_timer.borrow_mut().take() {
                id.remove();
            }
        });
        rows.append(&controls::row_with_subtitle(
            "Sync between devices",
            &sync_subtitle,
            &sync_control,
        ));

        let lock_index = u32::from(setting(&db, "storage_mode", "none") == "password");
        let lock_select = controls::select(&["None", "Password"], lock_index, 140);
        let confirmed = Rc::new(Cell::new(lock_index));
        let lock_dialog = dialog.downgrade();
        let db_lock = db.clone();
        let key_lock = storage_key.clone();
        lock_select.connect_selected_notify(move |select| {
            let requested = select.selected();
            if requested == confirmed.get() {
                return;
            }
            select.set_selected(confirmed.get());
            let Some(dialog) = lock_dialog.upgrade() else {
                return;
            };
            let db = db_lock.clone();
            let key = key_lock.clone();
            let keyring = keyring.clone();
            let confirmed = confirmed.clone();
            let select = select.downgrade();
            password_dialog::show_app_lock(
                &dialog,
                requested == 1,
                move |password| {
                    let result = if requested == 1 {
                        auth_core::app_lock::enable_password(&db, &key, &password, &keyring)
                    } else {
                        auth_core::app_lock::disable_password(&db, &key, &password, &keyring)
                    };
                    result.map_err(|error| error.to_string())
                },
                move || {
                    confirmed.set(requested);
                    if let Some(select) = select.upgrade() {
                        select.set_selected(requested);
                    }
                },
            );
        });
        rows.append(&controls::inline_row("App lock", &lock_select));
        let hide_switch = Switch::new();
        hide_switch.set_active(setting(&db, "hide_codes", "false") == "true");
        bind_toggle(
            &hide_switch,
            db.clone(),
            "hide_codes",
            &error,
            changed.clone(),
        );
        rows.append(&controls::inline_row("Hide codes", &hide_switch));
        content.append(&security);

        let (backups, rows) = controls::section("Backups");
        let auto_switch = Switch::new();
        let enabled = setting(&db, "auto_backup", "false") == "true"
            && db.get_setting("backup_password").ok().flatten().is_some();
        auto_switch.set_active(enabled);
        let subtitle = Label::new(Some(&backup_subtitle(&db)));
        rows.append(&controls::row_with_subtitle(
            "Automatic backups",
            &subtitle,
            &auto_switch,
        ));
        let directory = db
            .get_setting("backup_directory")
            .ok()
            .flatten()
            .map(PathBuf::from)
            .unwrap_or_else(auth_core::daily_backups::default_directory);
        let directory_label = Label::new(Some(&directory.to_string_lossy()));
        directory_label.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
        directory_label.set_max_width_chars(24);
        let change_folder = Button::builder()
            .label("Change folder")
            .css_classes(["proton-outline-btn"])
            .build();
        let folder_row =
            controls::row_with_subtitle("Backup folder", &directory_label, &change_folder);
        folder_row.set_visible(enabled);
        rows.append(&folder_row);
        let auto_confirmed = Rc::new(Cell::new(enabled));
        let auto_dialog = dialog.downgrade();
        let db_auto = db.clone();
        let key_auto = storage_key.clone();
        let auto_error = error.clone();
        let folder_row_weak = folder_row.downgrade();
        let auto_subtitle = subtitle.clone();
        auto_switch.connect_active_notify(move |switch| {
            let requested = switch.is_active();
            if requested == auto_confirmed.get() {
                return;
            }
            switch.set_active(auto_confirmed.get());
            if !requested {
                match auth_core::daily_backups::disable(&db_auto) {
                    Ok(()) => {
                        auto_confirmed.set(false);
                        switch.set_active(false);
                        if let Some(row) = folder_row_weak.upgrade() {
                            row.set_visible(false);
                        }
                        auto_error.set_visible(false);
                    }
                    Err(error) => controls::show_error(&auto_error, &error.to_string()),
                }
                return;
            }
            let Some(dialog) = auto_dialog.upgrade() else {
                return;
            };
            let db = db_auto.clone();
            let key = key_auto.clone();
            let directory = db
                .get_setting("backup_directory")
                .ok()
                .flatten()
                .map(PathBuf::from)
                .unwrap_or_else(auth_core::daily_backups::default_directory);
            let confirmed = auto_confirmed.clone();
            let switch = switch.downgrade();
            let row = folder_row_weak.clone();
            let subtitle = auto_subtitle.clone();
            let backup_db = db.clone();
            password_dialog::show(
                &dialog,
                "Set backup password",
                "",
                true,
                move |password| {
                    auth_core::daily_backups::enable(
                        &db,
                        &key,
                        &password,
                        &directory,
                        crate::backup_controller::now(),
                    )
                    .map(|_| ())
                    .map_err(|error| error.to_string())
                },
                move || {
                    subtitle.set_text(&backup_subtitle(&backup_db));
                    confirmed.set(true);
                    if let Some(switch) = switch.upgrade() {
                        switch.set_active(true);
                    }
                    if let Some(row) = row.upgrade() {
                        row.set_visible(true);
                    }
                },
            );
        });
        let folder_dialog = dialog.downgrade();
        let folder_db = db.clone();
        let folder_key = storage_key.clone();
        let folder_error = error.clone();
        change_folder.connect_clicked(move |_| {
            let Some(dialog) = folder_dialog.upgrade() else {
                return;
            };
            let db = folder_db.clone();
            let key = folder_key.clone();
            let label = directory_label.clone();
            let subtitle = subtitle.clone();
            let backup_db = db.clone();
            let error = folder_error.clone();
            glib::spawn_future_local(async move {
                let Some(parent) = root_window(&dialog) else {
                    return;
                };
                let files = controls::choose_files(
                    &parent, "Choose backup folder", FileChooserAction::SelectFolder, false, &[],
                ).await;
                if let Some(file) = files.first() {
                    let Some(path) = file.path() else {
                        controls::show_error(&error, "Choose a local folder");
                        return;
                    };
                    let display = path.to_string_lossy().to_string();
                    match gio::spawn_blocking(move || {
                        auth_core::daily_backups::change_directory(
                            &db,
                            &key,
                            &path,
                            crate::backup_controller::now(),
                        )
                    })
                    .await
                    {
                        Ok(Ok(_)) => {
                            label.set_text(&display);
                            subtitle.set_text(&backup_subtitle(&backup_db));
                            error.set_visible(false);
                        }
                        Ok(Err(problem)) => controls::show_error(&error, &problem.to_string()),
                        Err(_) => controls::show_error(
                            &error,
                            "Could not create a backup in this folder",
                        ),
                    }
                }
            });
        });
        content.append(&backups);

        let (appearance, rows) = controls::section("Appearance");
        let theme = match setting(&db, "theme", "auto").as_str() {
            "dark" => 1,
            "light" => 2,
            _ => 0,
        };
        let theme_select = controls::select(&["Automatic", "Dark", "Light"], theme, 140);
        let theme_db = db.clone();
        bind_select(
            &theme_select,
            db.clone(),
            "theme",
            &["auto", "dark", "light"],
            &error,
            Rc::new(move || crate::css::apply_theme(&setting(&theme_db, "theme", "auto"))),
        );
        rows.append(&controls::inline_row("Theme", &theme_select));
        let digit_select = controls::select(
            &["Plain", "Boxed"],
            u32::from(setting(&db, "digit_style", "plain") == "boxed"),
            140,
        );
        bind_select(
            &digit_select,
            db.clone(),
            "digit_style",
            &["plain", "boxed"],
            &error,
            changed.clone(),
        );
        rows.append(&controls::inline_row("Digit style", &digit_select));
        let animate_switch = Switch::new();
        animate_switch.set_active(setting(&db, "animate_codes", "true") != "false");
        bind_toggle(
            &animate_switch,
            db.clone(),
            "animate_codes",
            &error,
            changed,
        );
        rows.append(&controls::inline_row(
            "Animate code change",
            &animate_switch,
        ));
        content.append(&appearance);

        let (data, rows) = controls::section("Manage your data");
        let buttons = Box::new(Orientation::Horizontal, 16);
        buttons.set_homogeneous(true);
        buttons.add_css_class("settings-actions");
        let import = gtk4::MenuButton::builder()
            .label("Import")
            .direction(gtk4::ArrowType::None)
            .hexpand(true)
            .build();
        import.set_cursor_from_name(Some("pointer"));
        let export = Button::builder()
            .label("Export")
            .hexpand(true)
            .css_classes(["proton-outline-btn"])
            .build();
        export.set_cursor_from_name(Some("pointer"));
        let import_dialog = dialog.downgrade();
        let import_db = db.clone();
        let import_key = storage_key.clone();
        let import_error = error.clone();
        import.set_create_popup_func(move |button| {
            if button.popover().is_none() && let Some(dialog) = import_dialog.upgrade() {
                button.set_popover(Some(&crate::import_dialog::menu(
                    &dialog,
                    import_db.clone(),
                    import_key.clone(),
                    imported.clone(),
                    &import_error,
                )));
            }
        });
        let export_dialog = dialog.downgrade();
        export.connect_clicked(move |_| {
            if let Some(dialog) = export_dialog.upgrade() {
                Self::export_dialog(&dialog, db.clone(), storage_key.clone());
            }
        });
        buttons.append(&import);
        buttons.append(&export);
        rows.append(&buttons);
        content.append(&data);
        content.append(&error);
        crate::controls::present_modal(&dialog, parent);
    }

    fn export_dialog(parent: &adw::Dialog, db: Database, key: Zeroizing<Vec<u8>>) {
        let (dialog, content, _) = controls::compact_modal("Set export password");
        let password = controls::compact_password("Password");
        password.set_margin_top(1);
        let confirmation = controls::compact_password("Confirm password");
        content.append(&password);
        content.append(&confirmation);
        let error = controls::error_label();
        content.append(&error);
        let export = Button::builder()
            .label("Use this password")
            .hexpand(true)
            .margin_top(14)
            .css_classes(["cta-add-button"])
            .build();
        export.set_sensitive(false);
        export.set_cursor_from_name(Some("pointer"));
        password_dialog::bind_matching_passwords(&password, &confirmation, &export);
        let submit = export.downgrade();
        password.connect_activate(move |_| {
            if let Some(button) = submit.upgrade().filter(|b| b.is_sensitive()) {
                button.emit_clicked();
            }
        });
        let submit = export.downgrade();
        confirmation.connect_activate(move |_| {
            if let Some(button) = submit.upgrade().filter(|b| b.is_sensitive()) {
                button.emit_clicked();
            }
        });
        content.append(&export);
        let plain = Button::builder()
            .label("Export data without password")
            .hexpand(true)
            .margin_top(3)
            .css_classes(["proton-danger-btn"])
            .build();
        plain.set_cursor_from_name(Some("pointer"));
        content.append(&plain);
        let export_dialog = dialog.downgrade();
        let db_secure = db.clone();
        let key_secure = key.clone();
        let secure_error = error.clone();
        let password_for_submit = password.clone();
        export.connect_clicked(move |_| {
            let value = password_for_submit.text().to_string();
            if value.is_empty() {
                controls::show_error(&secure_error, "Enter an export password");
                return;
            }
            if value != confirmation.text() {
                controls::show_error(&secure_error, "Passwords do not match");
                return;
            }
            if let Some(dialog) = export_dialog.upgrade() {
                Self::save_export(
                    &dialog,
                    db_secure.clone(),
                    key_secure.clone(),
                    Some(value),
                    &secure_error,
                );
            }
        });
        let plain_dialog = dialog.downgrade();
        plain.connect_clicked(move |_| {
            if let Some(dialog) = plain_dialog.upgrade() {
                Self::save_export(&dialog, db.clone(), key.clone(), None, &error);
            }
        });
        crate::controls::present_modal(&dialog, parent);
        password.grab_focus();
    }

    fn save_export(
        dialog: &adw::Dialog,
        db: Database,
        key: Zeroizing<Vec<u8>>,
        password: Option<String>,
        error: &Label,
    ) {
        let dialog = dialog.clone();
        let error = error.clone();
        dialog.set_sensitive(false);
        glib::spawn_future_local(async move {
            let Some(parent) = root_window(&dialog) else {
                dialog.set_sensitive(true);
                return;
            };
            let files = controls::choose_files(
                &parent, "Save Orbit Backup", FileChooserAction::Save, false, &[],
            ).await;
            let Some(file) = files.first() else {
                dialog.set_sensitive(true);
                return;
            };
            let Some(path) = file.path() else {
                dialog.set_sensitive(true);
                controls::show_error(&error, "Choose a local file");
                return;
            };
            let result = gio::spawn_blocking(move || -> Result<(), BackupError> {
                let items = db.list_items(&key)?;
                let data = match password {
                    Some(password) => BackupManager::export_encrypted_json(&items, &password)?,
                    None => BackupManager::export_plain_json(&items)?,
                };
                auth_core::daily_backups::write_private_file(&path, data.as_bytes())
            })
            .await;
            dialog.set_sensitive(true);
            match result {
                Ok(Ok(())) => {
                    dialog.close();
                }
                Ok(Err(problem)) => controls::show_error(&error, &problem.to_string()),
                Err(_) => controls::show_error(&error, "Could not export your data"),
            }
        });
    }
}

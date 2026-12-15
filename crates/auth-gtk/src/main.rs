mod animated_card;
mod animated_code;
mod backup_controller;
mod controls;
mod css;
mod empty_state;
mod fonts;
mod grid_drag;
mod import_dialog;
mod item_dialog;
mod item_row;
mod navbar;
mod password_dialog;
mod preferences_dialog;
mod qr_scanner;
mod rounded_icon;
mod sync_controller;
mod sync_modal;
mod timer_ring;
mod unlock_view;
mod window;

use auth_core::{Database, KeyringAdapter, StorageKeyError};
use gtk4::gdk::Display;
use gtk4::prelude::*;
use gtk4::{CssProvider, glib};
use libadwaita as adw;
use libadwaita::prelude::*;
use window::MainWindow;

#[cfg(target_os = "linux")]
fn disable_core_dumps() {
    const PR_SET_DUMPABLE: i32 = 4;
    unsafe extern "C" {
        fn prctl(option: i32, arg2: usize, arg3: usize, arg4: usize, arg5: usize) -> i32;
    }
    unsafe {
        let _ = prctl(PR_SET_DUMPABLE, 0, 0, 0, 0);
    }
}

fn main() -> glib::ExitCode {
    if let Some(status) = controls::run_file_chooser() {
        return status;
    }
    #[cfg(target_os = "linux")]
    disable_core_dumps();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    // Keep the low-memory fallback unless the desktop explicitly selects a renderer.
    if std::env::var_os("GSK_RENDERER").is_none() {
        // No worker threads have started yet.
        unsafe { std::env::set_var("GSK_RENDERER", "cairo") };
    }
    fonts::register();
    gtk4::gio::resources_register_include!("auth.gresource").expect("embedded resources");

    let app = adw::Application::builder()
        .application_id("io.github.x0arch.AuthGtk")
        .build();

    app.connect_startup(|app| {
        if let Some(settings) = gtk4::Settings::default() {
            settings.set_gtk_error_bell(false);
            settings.set_gtk_enable_input_feedback_sounds(false);
            settings.set_gtk_enable_event_sounds(false);
        }
        css::track_theme(app);
        load_css();
    });

    app.connect_activate(|app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        let db_path = auth_core::db::default_db_path();
        let db = match Database::open(&db_path) {
            Ok(d) => d,
            Err(e) => {
                log::error!("Failed to open local database: {}", e);
                return;
            }
        };

        css::apply_theme(db.get_setting("theme").ok().flatten().as_deref().unwrap_or("auto"));
        let keyring = KeyringAdapter::default();
        match auth_core::app_lock::prepare_unlock(&db, &keyring) {
            Ok(Some(verifier)) => {
                let window = adw::ApplicationWindow::builder()
                    .application(app)
                    .title("Orbit")
                    .default_width(1080)
                    .default_height(720)
                    .build();
                window.add_css_class("main-app-window");

                let app_clone = app.clone();
                let window_weak = window.downgrade();
                let db_clone = db.clone();

                let unlock_view = unlock_view::UnlockView::new(
                    db.clone(),
                    verifier,
                    move |key| {
                        let Some(window) = window_weak.upgrade() else {
                            return;
                        };
                        MainWindow::in_window(
                            &app_clone,
                            &window,
                            db_clone.clone(),
                            key,
                            KeyringAdapter::default(),
                        );
                    },
                );

                window.set_content(Some(&unlock_view.container));
                window.present();
                return;
            }
            Ok(None) => {}
            Err(StorageKeyError::MissingVerifier | StorageKeyError::Serialization(_)) => {
                startup_error(app, "The app password configuration is missing or damaged. Restore your accounts from a backup.");
                return;
            }
            Err(error) => {
                log::error!("Could not prepare secure storage: {error}");
                startup_error(app, "Could not finish opening secure storage. Unlock your system keyring and open Authenticator again.");
                return;
            }
        }

        // Keyring mode (default)
        let key_result = if db.has_items().unwrap_or(true) {
            keyring.get_key().and_then(|key| key.ok_or(auth_core::StorageKeyError::InvalidKey))
        } else { keyring.get_or_create_key() };
        let storage_key = match key_result {
            Ok(k) => k,
            Err(e) => {
                log::error!("Failed to get encryption key from keyring: {}", e);
                startup_error(app, "Could not unlock secure storage. Unlock your system keyring and open Authenticator again.");
                return;
            }
        };

        let main_win = MainWindow::new(app, db, storage_key);
        main_win.window.present();
    });

    app.run()
}

fn startup_error(app: &adw::Application, message: &str) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Orbit")
        .default_width(480)
        .default_height(240)
        .build();
    window.add_css_class("main-app-window");
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 20);
    content.set_margin_start(32);
    content.set_margin_end(32);
    content.set_margin_top(32);
    content.set_margin_bottom(32);
    let label = gtk4::Label::new(Some(message));
    label.set_wrap(true);
    content.append(&label);
    let close = gtk4::Button::with_label("Close");
    let weak = window.downgrade();
    close.connect_clicked(move |_| {
        if let Some(window) = weak.upgrade() {
            window.close();
        }
    });
    content.append(&close);
    window.set_content(Some(&content));
    window.present();
}

fn load_css() {
    let provider = CssProvider::new();
    provider.load_from_string(css::PROTON_CSS);

    if let Some(display) = Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
    }
}

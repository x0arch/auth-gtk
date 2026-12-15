#![allow(deprecated)]

#[path = "../animated_card.rs"]
mod animated_card;
#[path = "../animated_code.rs"]
mod animated_code;
#[path = "../backup_controller.rs"]
mod backup_controller;
#[path = "../controls.rs"]
mod controls;
#[path = "../css.rs"]
mod css;
#[path = "../empty_state.rs"]
mod empty_state;
#[path = "../fonts.rs"]
mod fonts;
#[path = "../grid_drag.rs"]
mod grid_drag;
#[path = "../import_dialog.rs"]
mod import_dialog;
#[path = "../item_dialog.rs"]
mod item_dialog;
#[path = "../item_row.rs"]
mod item_row;
#[path = "../navbar.rs"]
mod navbar;
#[path = "../password_dialog.rs"]
mod password_dialog;
#[path = "../preferences_dialog.rs"]
mod preferences_dialog;
#[path = "../qr_scanner.rs"]
mod qr_scanner;
#[path = "../rounded_icon.rs"]
mod rounded_icon;
#[path = "../sync_controller.rs"]
mod sync_controller;
#[path = "../sync_modal.rs"]
mod sync_modal;
#[path = "../timer_ring.rs"]
mod timer_ring;
#[path = "../unlock_view.rs"]
mod unlock_view;
#[path = "../window.rs"]
mod window;

use gtk4::{Align, glib, prelude::*};
use libadwaita::{self as adw, prelude::*};
use std::{cell::Cell, rc::Rc, time::Duration};

async fn wait_until(message: &str, ready: impl Fn() -> bool) {
    let started = std::time::Instant::now();
    while !ready() {
        assert!(
            started.elapsed() < Duration::from_secs(8),
            "timed out: {message}"
        );
        glib::timeout_future(Duration::from_millis(25)).await;
    }
}

fn backdrop(widget: &gtk4::Widget, value: bool) {
    if value {
        widget.set_state_flags(gtk4::StateFlags::BACKDROP, false);
    } else {
        widget.unset_state_flags(gtk4::StateFlags::BACKDROP);
    }
    let mut child = widget.first_child();
    while let Some(w) = child {
        backdrop(&w, value);
        child = w.next_sibling();
    }
}

fn output_path(path: &str) -> std::path::PathBuf {
    let path = std::path::Path::new(path);
    if path.parent() == Some(std::path::Path::new("/tmp")) {
        std::env::temp_dir().join(path.file_name().unwrap())
    } else {
        path.to_owned()
    }
}

fn capture(widget: &impl IsA<gtk4::Widget>, window: &adw::ApplicationWindow, path: &str) {
    let widget = widget.as_ref();
    if std::env::var_os("PROTON_CHECK_METRICS").is_some() {
        let mut metrics = format!("{}x{}\n", widget.width(), widget.height());
        for child in descendants(widget) {
            if child.has_css_class("modal-header")
                || child.has_css_class("modal-header-title")
                || child.has_css_class("sync-description")
                || child.is::<gtk4::PasswordEntry>()
                || child.is::<gtk4::Button>()
                || child.is::<gtk4::Image>()
            {
                let text = child
                    .downcast_ref::<gtk4::Label>()
                    .map(|label| label.text().to_string())
                    .or_else(|| {
                        child
                            .downcast_ref::<gtk4::Button>()
                            .and_then(|button| button.label().map(|text| text.to_string()))
                    });
                metrics.push_str(&format!(
                    "{:?} {:?} {:?}\n",
                    child.css_classes(),
                    text,
                    child.compute_bounds(widget)
                ));
            }
        }
        std::fs::write(output_path(&format!("{path}.txt")), metrics).unwrap();
    }
    let viewport = widget
        .compute_bounds(&widget.parent().expect("snapshot parent"))
        .unwrap();
    let snapshot = gtk4::Snapshot::new();
    widget
        .parent()
        .expect("snapshot parent")
        .snapshot_child(widget, &snapshot);
    let node = snapshot.to_node().unwrap_or_else(|| {
        panic!(
            "snapshot node: {} {}x{} mapped={} visible={}",
            path,
            widget.width(),
            widget.height(),
            widget.is_mapped(),
            widget.is_visible()
        )
    });
    window
        .renderer()
        .expect("renderer")
        .render_texture(&node, Some(&viewport))
        .save_to_png(output_path(path))
        .expect("PNG");
}

fn capture_window(window: &adw::ApplicationWindow, path: &str) {
    let snapshot = gtk4::Snapshot::new();
    snapshot.render_background(
        &window.style_context(),
        0.,
        0.,
        window.width() as f64,
        window.height() as f64,
    );
    let mut child = window.first_child();
    while let Some(widget) = child {
        if widget.get_visible() && widget.is_mapped() {
            window.snapshot_child(&widget, &snapshot);
        }
        child = widget.next_sibling();
    }
    let node = snapshot.to_node().expect("window snapshot");
    window
        .renderer()
        .unwrap()
        .render_texture(
            &node,
            Some(&gtk4::graphene::Rect::new(
                0.,
                0.,
                window.width() as f32,
                window.height() as f32,
            )),
        )
        .save_to_png(output_path(path))
        .unwrap();
}

fn snapshot_bounds(widget: &impl IsA<gtk4::Widget>) -> gtk4::graphene::Rect {
    let snapshot = gtk4::Snapshot::new();
    widget.parent().unwrap().snapshot_child(widget, &snapshot);
    snapshot.to_node().unwrap().bounds()
}

fn descendants(widget: &impl IsA<gtk4::Widget>) -> Vec<gtk4::Widget> {
    let widget = widget.as_ref();
    let mut result = vec![widget.clone()];
    let mut child = widget.first_child();
    while let Some(widget) = child {
        result.extend(descendants(&widget));
        child = widget.next_sibling();
    }
    result
}

async fn review_add_states(
    window: adw::ApplicationWindow,
    add: gtk4::Button,
    app: adw::Application,
) {
    backdrop(window.upcast_ref(), false);
    add.grab_focus();
    glib::timeout_future(Duration::from_millis(120)).await;
    capture(&add, &window, "/tmp/proton-add-focused.png");
    capture_window(&window, "/tmp/proton-add-window.png");
    backdrop(window.upcast_ref(), true);
    glib::timeout_future(Duration::from_millis(120)).await;
    capture(&add, &window, "/tmp/proton-add-backdrop.png");
    backdrop(window.upcast_ref(), false);
    add.set_state_flags(gtk4::StateFlags::PRELIGHT, false);
    glib::timeout_future(Duration::from_millis(120)).await;
    capture(&add, &window, "/tmp/proton-add-hover.png");
    add.set_state_flags(gtk4::StateFlags::ACTIVE, false);
    glib::timeout_future(Duration::from_millis(120)).await;
    capture(&add, &window, "/tmp/proton-add-pressed.png");
    add.unset_state_flags(gtk4::StateFlags::ACTIVE | gtk4::StateFlags::PRELIGHT);
    item_dialog::ItemDialog::new_create(&window, |_| {});
    glib::timeout_future(Duration::from_millis(150)).await;
    window.visible_dialog().unwrap().force_close();
    glib::timeout_future(Duration::from_millis(150)).await;
    capture(&add, &window, "/tmp/proton-add-after-dialog.png");
    println!("Add snapshots: focused, inactive window, hover, press and closed dialog");
    app.quit();
}

async fn check_components(app: &adw::Application) {
    let db = auth_core::Database::open_in_memory().unwrap();
    let key = zeroize::Zeroizing::new(vec![42; 32]);
    let main = window::MainWindow::new(app, db.clone(), key.clone());
    main.window.present();
    glib::timeout_future(Duration::from_millis(120)).await;
    let stack = descendants(&main.window)
        .into_iter()
        .find_map(|w| w.downcast::<gtk4::Stack>().ok())
        .unwrap();
    assert_eq!(stack.visible_child_name().as_deref(), Some("empty"));
    let create = descendants(&main.window)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk4::Button>()
                .ok()
                .filter(|b| b.label().as_deref() == Some("Create new code"))
        })
        .unwrap();
    create.emit_clicked();
    let dialog = main.window.visible_dialog().unwrap();
    let fields: Vec<_> = descendants(&dialog)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk4::Entry>().ok())
        .collect();
    let save = descendants(&dialog)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk4::Button>()
                .ok()
                .filter(|b| b.label().as_deref() == Some("Save code"))
        })
        .unwrap();
    save.emit_clicked();
    assert!(db.list_items(&key).unwrap().is_empty());
    assert!(
        descendants(&dialog)
            .iter()
            .any(|w| w.has_css_class("form-error") && w.get_visible())
    );
    fields[0].set_text("component-test");
    // The official parser supports raw secrets as well as Base32. Whitespace
    // must still be rejected by the form, without creating an account.
    fields[1].set_text(" \t \n ");
    save.emit_clicked();
    assert!(db.list_items(&key).unwrap().is_empty());
    fields[1].set_text("JBSWY3DPEHPK3PXP");
    fields[2].set_text("Google");
    save.emit_clicked();
    assert_eq!(db.list_items(&key).unwrap().len(), 1);
    assert_eq!(stack.visible_child_name().as_deref(), Some("codes"));
    let item = db.list_items(&key).unwrap().remove(0);
    let row = item_row::ItemRow::new(item.clone());
    assert!(
        !descendants(&row.container)
            .iter()
            .any(|w| w.has_css_class("item-logo-fallback"))
    );
    dialog.force_close();
    glib::timeout_future(Duration::from_millis(120)).await;
    let old_card = {
        let card = descendants(&main.window)
            .into_iter()
            .find_map(|w| w.downcast::<animated_card::AnimatedCard>().ok())
            .unwrap();
        assert_eq!(
            card.cursor().and_then(|cursor| cursor.name()).as_deref(),
            Some("pointer")
        );
        let next = descendants(&card)
            .into_iter()
            .find(|w| w.has_css_class("item-next-code"))
            .unwrap();
        assert!(next.ancestor(gtk4::Button::static_type()).is_none());
        let copy_notifications = || {
            descendants(&main.window)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk4::Label>().ok())
                .map(|label| label.text().to_string())
                .filter(|text| matches!(text.as_str(), "One-time code copied" | "Next code copied"))
                .collect::<Vec<_>>()
        };
        let assert_copy_notification = |expected: &str| {
            assert_eq!(
                copy_notifications(),
                [expected],
                "copy notification did not update immediately"
            );
        };
        let clipboard = gtk4::gdk::Display::default().unwrap().clipboard();
        let current = descendants(&card)
            .into_iter()
            .find(|w| w.has_css_class("item-current-code"))
            .unwrap();
        let current = descendants(&current)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk4::Label>().ok())
            .map(|l| l.text().to_string())
            .collect::<String>()
            .replace(' ', "");
        let click = card
            .observe_controllers()
            .iter::<glib::Object>()
            .find_map(|c| {
                c.ok()?.downcast::<gtk4::GestureClick>().ok().filter(|g| {
                    g.propagation_phase() == gtk4::PropagationPhase::Bubble
                        && g.button() == gtk4::gdk::BUTTON_PRIMARY
                })
            })
            .unwrap();
        click.emit_by_name::<()>("released", &[&1i32, &20.0f64, &40.0f64]);
        assert_eq!(
            clipboard.read_text_future().await.unwrap().as_deref(),
            Some(current.as_str())
        );
        assert_copy_notification("One-time code copied");
        let next_text = next.downcast_ref::<gtk4::Label>().unwrap().text().replace(' ', "");
        let bounds = next.compute_bounds(&card).unwrap();
        let click_next = || click.emit_by_name::<()>(
            "released",
            &[
                &1i32,
                &((bounds.x() + bounds.width() / 2.) as f64),
                &((bounds.y() + bounds.height() / 2.) as f64),
            ],
        );
        clipboard.set_text("next-guard");
        for _ in 0..5 {
            click_next();
            assert_copy_notification("Next code copied");
        }
        assert_eq!(
            clipboard.read_text_future().await.unwrap().as_deref(),
            Some(next_text.as_str())
        );
        glib::timeout_future(Duration::from_millis(3300)).await;
        click_next();
        glib::timeout_future(Duration::from_millis(2500)).await;
        assert_copy_notification("Next code copied");
        wait_until("last copy notification expires", || {
            copy_notifications().is_empty()
        })
        .await;
        glib::timeout_future(Duration::from_millis(250)).await;
        assert!(
            copy_notifications().is_empty(),
            "stale copy notification reappeared"
        );
        click_next();
        assert_copy_notification("Next code copied");
        println!("Copy notifications: immediate replacement, timeout reset and no backlog: OK");
        gtk4::Settings::default()
            .unwrap()
            .set_gtk_enable_animations(true);
        let normal = snapshot_bounds(&card);
        card.set_pressed(true);
        glib::timeout_future(Duration::from_millis(160)).await;
        let pressed = snapshot_bounds(&card);
        assert!(
            pressed.width() < normal.width() - 1.,
            "card did not shrink on press"
        );
        card.set_pressed(false);
        glib::timeout_future(Duration::from_millis(200)).await;
        assert!(
            (snapshot_bounds(&card).width() - normal.width()).abs() < 0.1,
            "card stayed pressed"
        );
        card.downgrade()
    };
    db.set_setting("hide_codes", "true").unwrap();
    gtk4::prelude::WidgetExt::activate_action(&main.window, "win.reload-items", None).unwrap();
    glib::timeout_future(Duration::from_millis(160)).await;
    assert!(
        old_card.upgrade().is_none(),
        "reloading accounts retained the old card"
    );
    let hidden = descendants(&main.window)
        .into_iter()
        .find_map(|w| w.downcast::<animated_card::AnimatedCard>().ok())
        .unwrap();
    let click = hidden.observe_controllers().iter::<glib::Object>()
        .find_map(|c| c.ok()?.downcast::<gtk4::GestureClick>().ok().filter(|g| {
            g.propagation_phase() == gtk4::PropagationPhase::Bubble
                && g.button() == gtk4::gdk::BUTTON_PRIMARY
        })).unwrap();
    gtk4::gdk::Display::default().unwrap().clipboard().set_text("hidden-guard");
    click.emit_by_name::<()>("released", &[&1i32, &20.0f64, &40.0f64]);
    let hidden_code = gtk4::gdk::Display::default()
        .unwrap()
        .clipboard()
        .read_text_future()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(hidden_code.len(), 6);
    assert!(
        hidden_code.chars().all(|c| c.is_ascii_digit()),
        "hidden card copied the mask instead of the code"
    );
    drop(hidden);
    println!("Card pointer, press/release, separate Next copy, hidden codes and row disposal: OK");
    row.item.borrow_mut().payload.issuer = "Unknown service".into();
    row.refresh_labels();
    assert!(
        descendants(&row.container)
            .iter()
            .any(|w| w.has_css_class("item-logo-fallback"))
    );
    row.item.borrow_mut().payload.issuer = "GitHub".into();
    row.refresh_labels();
    assert!(
        !descendants(&row.container)
            .iter()
            .any(|w| w.has_css_class("item-logo-fallback"))
    );
    let search = descendants(&main.window)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk4::Entry>()
                .ok()
                .filter(|entry| entry.has_css_class("proton-search-input"))
        })
        .unwrap();
    search.set_text("no-match-for-this-query");
    assert_eq!(stack.visible_child_name().as_deref(), Some("empty"));
    search.set_text("");
    assert_eq!(stack.visible_child_name().as_deref(), Some("codes"));
    let card = descendants(&main.window)
        .into_iter()
        .find_map(|w| w.downcast::<animated_card::AnimatedCard>().ok())
        .unwrap();
    let context = card
        .observe_controllers()
        .iter::<glib::Object>()
        .find_map(|c| {
            c.ok()?
                .downcast::<gtk4::GestureClick>()
                .ok()
                .filter(|g| g.button() == gtk4::gdk::BUTTON_SECONDARY)
        })
        .unwrap();
    for confirm_delete in [false, true] {
        context.emit_by_name::<()>("pressed", &[&1i32, &20.0f64, &20.0f64]);
        let popup = descendants(&card)
            .into_iter()
            .find_map(|w| w.downcast::<gtk4::Popover>().ok())
            .unwrap();
        let delete = descendants(&popup)
            .into_iter()
            .find_map(|w| {
                w.downcast::<gtk4::Button>()
                    .ok()
                    .filter(|b| b.label().as_deref() == Some("Delete"))
            })
            .unwrap();
        delete.emit_clicked();
        glib::timeout_future(Duration::from_millis(250)).await;
        let dialog = main.window.visible_dialog().unwrap();
        assert!(dialog.has_css_class("delete-dialog"));
        assert_eq!(dialog.child().unwrap().width(), 320);
        capture(
            &dialog.child().unwrap(),
            &main.window,
            "/tmp/proton-auth-resume-delete.png",
        );
        let response = if confirm_delete { "Confirm" } else { "Cancel" };
        let button = descendants(&dialog)
            .into_iter()
            .find_map(|w| {
                w.downcast::<gtk4::Button>()
                    .ok()
                    .filter(|b| b.label().as_deref() == Some(response))
            })
            .unwrap();
        assert!(button.allocated_width() >= 270);
        button.emit_clicked();
        glib::timeout_future(Duration::from_millis(200)).await;
        assert_eq!(
            db.list_items(&key).unwrap().len(),
            usize::from(!confirm_delete)
        );
    }
    assert_eq!(stack.visible_child_name().as_deref(), Some("empty"));
    println!("Empty screen, create validation, search, reload and embedded icon refresh: OK");

    // Use a mapped, isolated window so GtkSwitch's frame-clock animation runs.
    main.window.present();
    let sync = sync_controller::SyncController::new(db.clone(), key.clone(), || {});
    preferences_dialog::PreferencesDialog::show(
        &main.window,
        db,
        key,
        sync.clone(),
        auth_core::KeyringAdapter::default(),
        || {},
        || {},
    );
    glib::timeout_future(Duration::from_millis(300)).await;
    let settings = main.window.visible_dialog().unwrap();
    let switch = descendants(&settings)
        .into_iter()
        .find_map(|w| w.downcast::<gtk4::Switch>().ok())
        .unwrap();
    gtk4::Settings::default()
        .unwrap()
        .set_gtk_enable_animations(true);
    for _ in 0..12 {
        assert!(!switch.is_active());
        switch.emit_activate();
        glib::timeout_future(Duration::from_millis(260)).await;
        let prompt = main.window.visible_dialog().unwrap();
        assert!(
            prompt.has_css_class("sync-dialog"),
            "switch failed to open sign-in prompt"
        );
        assert!(switch.is_active() && switch.state());
        prompt.force_close();
        glib::timeout_future(Duration::from_millis(220)).await;
        assert!(!switch.is_active() && !switch.state());
    }
    sync.status.borrow_mut().busy = true;
    glib::timeout_future(Duration::from_millis(220)).await;
    assert!(switch.is_active() && !switch.is_sensitive());
    let spinner = descendants(&settings)
        .into_iter()
        .find_map(|w| w.downcast::<gtk4::Spinner>().ok())
        .unwrap();
    assert!(spinner.is_spinning() && spinner.get_visible());
    sync.status.borrow_mut().busy = false;
    sync.status.borrow_mut().error = Some("test failure".into());
    glib::timeout_future(Duration::from_millis(220)).await;
    assert!(!switch.is_active() && switch.is_sensitive() && !spinner.is_spinning());

    glib::timeout_future(Duration::from_millis(240)).await;
    capture_window(&main.window, "/tmp/proton-auth-resume-settings-root.png");
    let export = descendants(&settings)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk4::Button>()
                .ok()
                .filter(|b| b.label().as_deref() == Some("Export"))
        })
        .unwrap();
    export.emit_clicked();
    glib::timeout_future(Duration::from_millis(350)).await;
    let export_dialog = main.window.visible_dialog().unwrap();
    assert!(
        export_dialog.has_css_class("nested-dialog") && settings.has_css_class("covered-dialog")
    );
    let passwords: Vec<_> = descendants(&export_dialog)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk4::PasswordEntry>().ok())
        .collect();
    assert_eq!(passwords.len(), 2);
    for password in &passwords {
        assert!(
            password.allocated_height() <= 38,
            "password input too tall: {}",
            password.allocated_height()
        );
    }
    let submit = descendants(&export_dialog)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk4::Button>()
                .ok()
                .filter(|b| b.label().as_deref() == Some("Use this password"))
        })
        .unwrap();
    assert!(!submit.is_sensitive());
    passwords[0].set_text("visual-test-password");
    passwords[1].set_text("mismatch");
    assert!(!submit.is_sensitive());
    passwords[1].set_text("visual-test-password");
    assert!(submit.is_sensitive());
    assert!(
        submit.allocated_width() >= 340,
        "export button is not full width"
    );
    passwords[0].set_text("");
    passwords[1].set_text("");
    capture(
        &export_dialog.child().unwrap(),
        &main.window,
        "/tmp/proton-auth-resume-export.png",
    );
    capture_window(&main.window, "/tmp/proton-auth-resume-export-root.png");
    export_dialog.force_close();
    glib::timeout_future(Duration::from_millis(250)).await;
    assert!(!settings.has_css_class("covered-dialog"));
    let import = descendants(&settings)
        .into_iter()
        .find_map(|w| w.downcast::<gtk4::MenuButton>().ok())
        .unwrap();
    import.popup();
    let popup = import.popover().unwrap();
    glib::timeout_future(Duration::from_millis(150)).await;
    let providers: Vec<_> = descendants(&popup)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk4::Button>().ok())
        .collect();
    assert_eq!(providers.len(), 10);
    providers
        .iter()
        .find(|b| b.label().as_deref() == Some("Proton Authenticator"))
        .unwrap()
        .emit_clicked();
    glib::timeout_future(Duration::from_millis(300)).await;
    let instructions = main.window.visible_dialog().unwrap();
    assert!(instructions.has_css_class("import-dialog"));
    assert_eq!(instructions.child().unwrap().width(), 392);
    capture(
        &instructions.child().unwrap(),
        &main.window,
        "/tmp/proton-auth-resume-import.png",
    );
    instructions.force_close();
    glib::timeout_future(Duration::from_millis(150)).await;
    popup.popup();
    providers
        .iter()
        .find(|b| b.label().as_deref() == Some("Authy"))
        .unwrap()
        .emit_clicked();
    let unsupported = main.window.visible_dialog().unwrap();
    assert!(!descendants(&unsupported).into_iter().any(|w| {
        w.downcast::<gtk4::Button>()
            .is_ok_and(|b| b.label().as_deref() == Some("Import"))
    }));
    unsupported.force_close();
    glib::timeout_future(Duration::from_millis(150)).await;
    for provider in providers
        .iter()
        .filter(|p| !matches!(p.label().as_deref(), Some("Authy" | "Proton Authenticator")))
    {
        provider.emit_clicked();
        glib::timeout_future(Duration::from_millis(180)).await;
        let instructions = main.window.visible_dialog().unwrap();
        let card = instructions.child().unwrap();
        let name = provider.label().unwrap();
        assert_eq!(card.width(), 392, "{name}: import dialog width");
        assert!(
            card.height() < main.window.height(),
            "{name}: import dialog clipped"
        );
        capture(
            &card,
            &main.window,
            &format!(
                "/tmp/authgtk-import-{}.png",
                name.to_lowercase().replace(' ', "-")
            ),
        );
        instructions.force_close();
        glib::timeout_future(Duration::from_millis(100)).await;
    }
    println!("All 10 import provider dialogs: layout and actions OK");
    let confirmed = Rc::new(Cell::new(false));
    let success = confirmed.clone();
    let password_dialog =
        password_dialog::show_app_lock(&settings, true, |_| Ok(()), move || success.set(true));
    glib::timeout_future(Duration::from_millis(200)).await;
    let password = descendants(&password_dialog)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk4::PasswordEntry>()
                .ok()
                .filter(|p| p.get_visible())
        })
        .unwrap();
    let create = descendants(&password_dialog)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk4::Button>()
                .ok()
                .filter(|b| b.label().as_deref() == Some("Create"))
        })
        .unwrap();
    capture(
        &password_dialog.child().unwrap(),
        &main.window,
        "/tmp/authgtk-create-password.png",
    );
    password.set_text("test-password");
    create.emit_clicked();
    assert!(password.text().is_empty() && !confirmed.get());
    glib::timeout_future(Duration::from_millis(100)).await;
    capture(
        &password_dialog.child().unwrap(),
        &main.window,
        "/tmp/authgtk-confirm-new-password.png",
    );
    password.set_text("test-password");
    create.emit_clicked();
    glib::timeout_future(Duration::from_millis(200)).await;
    assert!(confirmed.get());
    println!(
        "Compact export, password matching, import providers, unsupported providers and app password confirmation: OK"
    );
    settings.force_close();

    // Icon geometry must stay identical when a brand image is replaced by a letter.
    let box_ = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    box_.append(&row.container);
    main.window.set_content(Some(&box_));
    glib::timeout_future(Duration::from_millis(120)).await;
    let icon = descendants(&row.container)
        .into_iter()
        .find(|w| w.has_css_class("item-logo-box"))
        .unwrap();
    let title = descendants(&row.container)
        .into_iter()
        .find(|w| w.has_css_class("item-issuer-title"))
        .unwrap();
    let branded_bounds = icon.compute_bounds(&row.container).unwrap();
    let branded_title = title.compute_bounds(&row.container).unwrap();
    row.item.borrow_mut().payload.issuer.clear();
    // Non-ASCII title without ASCII letters verifies the "–" monogram fallback.
    row.item.borrow_mut().payload.name = "Letter avatar".into();
    row.refresh_labels();
    glib::timeout_future(Duration::from_millis(120)).await;
    let letter_bounds = icon.compute_bounds(&row.container).unwrap();
    let letter_title = title.compute_bounds(&row.container).unwrap();
    println!(
        "Icon geometry: image={branded_bounds:?}, letter={letter_bounds:?}; titles={branded_title:?} -> {letter_title:?}"
    );
    assert_eq!(branded_bounds.width(), 36.);
    assert_eq!(letter_bounds.width(), 36.);
    assert_eq!(letter_bounds.x(), branded_bounds.x());
    assert_eq!(letter_title.x(), branded_title.x());
    assert!(
        descendants(&icon)
            .into_iter()
            .any(|w| w.downcast::<gtk4::Label>().is_ok_and(|l| l.text() == "–"))
    );
    capture(&icon, &main.window, "/tmp/proton-auth-resume-letter.png");
    println!("Sync animation: 12 open/cancel cycles, busy/error recovery and spinner: OK");
    println!("Letter icon: fixed 36px width and unchanged title alignment: OK");
    for filename in [
        "GoogleAuthenticatorExport_1.png",
        "GoogleAuthImportScreenshotCropped.jpg",
    ] {
        let bytes = std::fs::read(format!(
            "vendor/proton-authenticator/test_data/qr/{filename}"
        ))
        .unwrap();
        let uri = qr_scanner::QrScanner::decode_png_bytes(&bytes).unwrap();
        let items = auth_core::BackupManager::import_from(
            auth_core::ImportSource::Google,
            uri.as_bytes(),
            Some(filename),
            None,
        )
        .unwrap();
        assert!(!items.is_empty());
    }
    println!("Google import from PNG and JPEG QR images: OK");

    let unlock_db = auth_core::Database::open_in_memory().unwrap();
    let unlock_key = zeroize::Zeroizing::new(vec![42; 32]);
    let dummy_item = auth_core::AuthenticatorItem {
        payload: auth_core::EntryPayload {
            id: "unlock-item".into(),
            name: "user@example.test".into(),
            issuer: String::new(),
            secret: "JBSWY3DPEHPK3PXP".into(),
            note: String::new(),
            uri: "otpauth://totp/user@example.test?secret=JBSWY3DPEHPK3PXP".into(),
            period: 30,
            digits: 6,
            algorithm: auth_core::models::HashAlgorithm::Sha1,
            entry_type: auth_core::models::EntryType::Totp,
        },
        sync_metadata: None,
        local_modify_time: None,
        sort_order: 0,
    };
    unlock_db.insert_item(&dummy_item, &unlock_key).unwrap();
    let verifier = auth_core::PasswordComponents::wrap("unlock-secret", &unlock_key).unwrap();
    let unlock = unlock_view::UnlockView::new(unlock_db.clone(), verifier.clone(), |_| {
        panic!("wrong password must not unlock");
    });
    main.window.set_content(Some(&unlock.container));
    glib::timeout_future(Duration::from_millis(180)).await;
    let labels: Vec<_> = descendants(&unlock.container)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk4::Label>().ok())
        .map(|l| l.text().to_string())
        .collect();
    assert!(labels.iter().any(|t| t == "Unlock Authenticator"));
    assert!(labels.iter().any(|t| t == "Enter your password:"));
    let icon_img = descendants(&unlock.container)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk4::Image>()
                .ok()
                .filter(|img| img.pixel_size() == 64)
        })
        .unwrap();
    let pass_entry = descendants(&unlock.container)
        .into_iter()
        .find_map(|w| w.downcast::<gtk4::PasswordEntry>().ok())
        .unwrap();
    let peek_img = descendants(&pass_entry)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk4::Image>()
                .ok()
                .filter(|i| i.has_css_class("password-peek-icon"))
        })
        .expect("unlock peek eye image");
    assert_eq!(
        peek_img.cursor().and_then(|c| c.name()).as_deref(),
        Some("pointer")
    );
    let unlock_btn = descendants(&unlock.container)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk4::Button>()
                .ok()
                .filter(|b| b.label().as_deref() == Some("Unlock"))
        })
        .unwrap();
    assert!(unlock_btn.has_css_class("cta-add-button"));
    let entry_bounds = pass_entry.compute_bounds(&main.window).unwrap();
    let btn_bounds = unlock_btn.compute_bounds(&main.window).unwrap();
    let icon_bounds = icon_img.compute_bounds(&main.window).unwrap();
    assert!(
        entry_bounds.height() <= 48.,
        "unlock entry should be single line, got {}",
        entry_bounds.height()
    );
    assert!(
        (entry_bounds.width() - btn_bounds.width()).abs() <= 1.,
        "unlock button width {} != entry width {}",
        btn_bounds.width(),
        entry_bounds.width()
    );
    let win_w = main.window.width() as f32;
    let win_h = main.window.height() as f32;
    let block_center_x = btn_bounds.x() + btn_bounds.width() / 2.;
    let block_top = icon_bounds.y();
    let block_bottom = btn_bounds.y() + btn_bounds.height();
    let block_center_y = (block_top + block_bottom) / 2.;
    assert!(
        (block_center_x - win_w / 2.).abs() <= 2.,
        "unlock block not centered horizontally: {block_center_x} vs {}",
        win_w / 2.
    );
    assert!(
        (block_center_y - win_h / 2.).abs() <= 12.,
        "unlock block not centered vertically: {block_center_y} vs {}",
        win_h / 2.
    );
    println!(
        "Unlock screen: entry={}x{} btn={}x{} center=({:.1},{:.1}) on {}x{}",
        entry_bounds.width(),
        entry_bounds.height(),
        btn_bounds.width(),
        btn_bounds.height(),
        block_center_x,
        block_center_y,
        win_w,
        win_h
    );
    capture_window(&main.window, "/tmp/proton-verify-unlock.png");
    unlock.container.grab_focus();
    glib::timeout_future(Duration::from_millis(80)).await;
    capture_window(&main.window, "/tmp/proton-verify-unlock-unfocused.png");
    pass_entry.set_text("wrong-password");
    unlock_btn.emit_clicked();
    wait_until("wrong password response", || {
        unlock_btn.label().as_deref() == Some("Please wait…")
    })
    .await;
    assert!(!unlock_btn.is_sensitive());
    glib::timeout_future(Duration::from_millis(100)).await;
    assert!(
        pass_entry.text().is_empty(),
        "wrong password must clear entry, got {:?}",
        pass_entry.text()
    );
    let err_title = descendants(&unlock.container)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk4::Label>()
                .ok()
                .filter(|l| l.has_css_class("unlock-error-title"))
        })
        .unwrap();
    let err_sub = descendants(&unlock.container)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk4::Label>()
                .ok()
                .filter(|l| l.has_css_class("unlock-error-subtitle"))
        })
        .unwrap();
    let sub_lbl = descendants(&unlock.container)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk4::Label>()
                .ok()
                .filter(|l| l.has_css_class("unlock-subtitle"))
        })
        .unwrap();
    let toast_box = descendants(&unlock.container)
        .into_iter()
        .find(|w| w.has_css_class("unlock-danger-toast"))
        .unwrap();
    assert!(!sub_lbl.is_visible());
    assert!(err_title.is_visible() && err_title.text() == "Could not unlock Authenticator.");
    assert!(
        err_sub.is_visible()
            && err_sub.text()
                == "Check your password. If it is correct, restore your accounts from a backup."
    );
    assert!(
        err_sub.compute_bounds(&main.window).unwrap().y() < entry_bounds.y(),
        "unlock error must sit above password input"
    );
    assert!(toast_box.is_visible());
    assert!(descendants(&toast_box).into_iter().any(|w| {
        w.downcast::<gtk4::Label>()
            .is_ok_and(|l| l.text() == "Try again in 1 s.")
    }));
    capture_window(&main.window, "/tmp/proton-verify-unlock-wrong.png");
    wait_until("unlock retry becomes available", || {
        unlock_btn.is_sensitive()
    })
    .await;

    unlock_db
        .set_setting("failed_unlock_attempts", "9")
        .unwrap();
    pass_entry.set_text("wrong-tenth");
    unlock_btn.emit_clicked();
    wait_until("tenth failed password response", || {
        unlock_btn.label().as_deref() == Some("Please wait…")
    })
    .await;
    assert!(
        unlock_db.has_items().unwrap(),
        "items must remain after 10 wrong attempts"
    );
    println!("Unlock focus, password visibility, retry delay and data preservation: OK");

    let startup_db = auth_core::Database::open_in_memory().unwrap();
    startup_db.insert_item(&dummy_item, &unlock_key).unwrap();
    let shell = adw::ApplicationWindow::builder()
        .application(app)
        .default_width(1080)
        .default_height(720)
        .build();
    shell.add_css_class("main-app-window");
    let unmapped = Rc::new(Cell::new(0));
    let counter = unmapped.clone();
    shell.connect_unmap(move |_| counter.set(counter.get() + 1));
    let weak_shell = shell.downgrade();
    let unlocked_app = app.clone();
    let startup = unlock_view::UnlockView::new(startup_db.clone(), verifier, move |key| {
        window::MainWindow::in_window(
            &unlocked_app,
            &weak_shell.upgrade().unwrap(),
            startup_db.clone(),
            key,
            auth_core::KeyringAdapter::default(),
        );
    });
    shell.set_content(Some(&startup.container));
    shell.present();
    glib::timeout_future(Duration::from_millis(200)).await;
    let native_surface = shell.surface().unwrap();
    let geometry = (shell.width(), shell.height());
    let window_count = app.windows().len();
    let password = descendants(&startup.container)
        .into_iter()
        .find_map(|w| w.downcast::<gtk4::PasswordEntry>().ok())
        .unwrap();
    password.set_text("unlock-secret");
    password.emit_activate();
    wait_until("unlock changes the current window contents", || {
        shell
            .content()
            .is_some_and(|content| content.is::<adw::ToastOverlay>())
    })
    .await;
    glib::timeout_future(Duration::from_millis(150)).await;
    assert_eq!(
        shell.surface().unwrap(),
        native_surface,
        "unlock replaced the native surface"
    );
    assert_eq!(
        (shell.width(), shell.height()),
        geometry,
        "unlock changed the window geometry"
    );
    assert_eq!(
        app.windows().len(),
        window_count,
        "unlock created another window"
    );
    assert_eq!(unmapped.get(), 0, "unlock hid the window");
    assert!(
        descendants(&shell)
            .iter()
            .any(|w| w.has_css_class("item-current-code"))
    );
    println!("Startup unlock preserves native surface, geometry and window count: OK");
    shell.destroy();
    main.window.destroy();
}

async fn check_dialogs(
    window: adw::ApplicationWindow,
    db: auth_core::Database,
    key: zeroize::Zeroizing<Vec<u8>>,
    app: adw::Application,
    tag: String,
) {
    gtk4::Settings::default()
        .unwrap()
        .set_gtk_enable_animations(true);
    db.set_setting("last_backup_epoch", "1777608000").unwrap();
    let sync = sync_controller::SyncController::new(db.clone(), key.clone(), || {});
    preferences_dialog::PreferencesDialog::show(
        &window,
        db.clone(),
        key,
        sync.clone(),
        auth_core::KeyringAdapter::default(),
        || {},
        || {},
    );
    glib::timeout_future(Duration::from_millis(500)).await;
    let dialog = window.visible_dialog().expect("settings dialog");
    if let Ok(path) = std::env::var("PROTON_CHECK_SETTINGS_SHOT") {
        capture_window(&window, &path);
    }
    let widgets = descendants(&dialog);
    assert!(widgets.iter().any(|widget| {
        widget
            .clone()
            .downcast::<gtk4::Label>()
            .is_ok_and(|label| label.text() == "Theme")
    }));
    assert!(widgets.iter().any(|w| w.downcast_ref::<gtk4::Label>()
        .is_some_and(|label| label.text().contains("Last backup:"))));
    let switches: Vec<_> = widgets
        .iter()
        .filter_map(|widget| widget.clone().downcast::<gtk4::Switch>().ok())
        .collect();
    let selects: Vec<_> = widgets
        .iter()
        .filter_map(|widget| widget.clone().downcast::<gtk4::DropDown>().ok())
        .collect();
    for select in &selects {
        assert!(select.height() <= 38, "select height: {}", select.height());
    }
    println!(
        "Settings: {} switches, {} selects, heights {:?}",
        switches.len(),
        selects.len(),
        selects
            .iter()
            .map(|select| select.height())
            .collect::<Vec<_>>()
    );
    switches[1].set_active(true);
    switches[3].set_active(false);
    for (index, name) in [(2, "light"), (1, "dark"), (0, "auto")] {
        selects[1].set_selected(index);
        assert_eq!(db.get_setting("theme").unwrap().as_deref(), Some(name));
        if name != "auto" {
            assert_eq!(window.has_css_class("auth-light"), name == "light");
        }
    }
    selects[2].set_selected(1);
    assert_eq!(
        db.get_setting("hide_codes").unwrap().as_deref(),
        Some("true")
    );
    assert_eq!(
        db.get_setting("animate_codes").unwrap().as_deref(),
        Some("false")
    );
    assert_eq!(
        db.get_setting("digit_style").unwrap().as_deref(),
        Some("boxed")
    );
    glib::timeout_future(Duration::from_millis(300)).await;
    let import_btn = descendants(&dialog)
        .into_iter()
        .find_map(|w| w.downcast::<gtk4::MenuButton>().ok())
        .unwrap();
    let export_btn = descendants(&dialog)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk4::Button>()
                .ok()
                .filter(|b| b.label().as_deref() == Some("Export"))
        })
        .unwrap();
    let import_bounds = import_btn.compute_bounds(&dialog).unwrap();
    let export_bounds = export_btn.compute_bounds(&dialog).unwrap();
    assert!(
        import_bounds.height() <= 38. && export_bounds.height() <= 38.,
        "import/export too tall: {} vs {}",
        import_bounds.height(),
        export_bounds.height()
    );
    assert!(
        (import_bounds.height() - export_bounds.height()).abs() <= 1.
            && (import_bounds.width() - export_bounds.width()).abs() <= 1.,
        "import/export size mismatch: {}x{} vs {}x{}",
        import_bounds.width(),
        import_bounds.height(),
        export_bounds.width(),
        export_bounds.height()
    );
    capture(
        &dialog.child().unwrap(),
        &window,
        &format!("/tmp/proton-{tag}-settings.png"),
    );
    import_btn.popup();
    let import_popup = import_btn.popover().unwrap();
    glib::timeout_future(Duration::from_millis(250)).await;
    let popup_bounds = import_popup
        .child()
        .unwrap()
        .compute_bounds(&import_popup)
        .unwrap();
    capture_window(
        &window,
        &format!("/tmp/proton-{tag}-settings-import-root.png"),
    );
    capture(
        &import_popup.child().unwrap(),
        &window,
        &format!("/tmp/proton-{tag}-import-menu.png"),
    );
    for btn in descendants(&import_popup)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk4::Button>().ok())
    {
        if let Some(lbl) = btn.child().and_downcast::<gtk4::Label>() {
            assert_eq!(
                lbl.xalign(),
                0.5,
                "import item {:?} must be centered",
                lbl.text()
            );
        }
    }
    // Wayland popups use parent-surface coordinates, including CSD shadow
    // extents. Compare both centers in that coordinate space.
    let surface = import_popup.surface().unwrap();
    let popup = surface.clone().dynamic_cast::<gtk4::gdk::Popup>().unwrap();
    let anchor = import_btn.compute_bounds(&window).unwrap();
    let btn_cx = f64::from(anchor.x() + anchor.width() / 2.) + window.surface_transform().0;
    let pop_cx = f64::from(popup.position_x()) + f64::from(surface.width()) / 2.;
    assert!(
        (btn_cx - pop_cx).abs() <= 1.,
        "import popover not centered: {pop_cx} vs {btn_cx}"
    );
    println!(
        "Import menu centered on button (native coordinates): delta={:.1}px",
        pop_cx - btn_cx
    );
    println!(
        "Settings actions: import={:.0}x{:.0} export={:.0}x{:.0} import_menu={:.0}x{:.0}",
        import_bounds.width(),
        import_bounds.height(),
        export_bounds.width(),
        export_bounds.height(),
        popup_bounds.width(),
        popup_bounds.height()
    );
    capture(
        &import_popup.child().unwrap(),
        &window,
        &format!("/tmp/proton-{tag}-import-menu.png"),
    );
    capture_window(
        &window,
        &format!("/tmp/proton-{tag}-settings-import-root.png"),
    );
    import_popup.popdown();
    let confirm_pw = password_dialog::show_app_lock(&dialog, false, |_| Ok(()), || {});
    glib::timeout_future(Duration::from_millis(250)).await;
    capture_window(&window, &format!("/tmp/proton-{tag}-confirm-pw.png"));
    confirm_pw.force_close();
    glib::timeout_future(Duration::from_millis(120)).await;
    selects[0]
        .first_child()
        .unwrap()
        .downcast::<gtk4::ToggleButton>()
        .unwrap()
        .set_active(true);
    glib::timeout_future(Duration::from_millis(300)).await;
    let popup = descendants(&selects[0])
        .into_iter()
        .find_map(|widget| widget.downcast::<gtk4::Popover>().ok())
        .unwrap();
    capture(
        &popup.child().unwrap(),
        &window,
        &format!("/tmp/proton-{tag}-select.png"),
    );
    popup.popdown();
    sync_modal::ProtonSyncModal::show(&dialog, sync);
    glib::timeout_future(Duration::from_millis(500)).await;
    let sync_dialog = window.visible_dialog().expect("sync dialog");
    let card = sync_dialog.child().unwrap();
    assert_eq!(card.width(), 480, "sync dialog width");
    assert!(
        card.height() >= 600,
        "sync dialog too short: {}",
        card.height()
    );
    let buttons: Vec<_> = descendants(&sync_dialog)
        .into_iter()
        .filter(|widget| widget.has_css_class("sync-action"))
        .collect();
    capture(&card, &window, &format!("/tmp/proton-{tag}-sync.png"));
    for button in &buttons {
        let bounds = button.compute_bounds(&card).unwrap();
        assert!(
            (bounds.width() - 416.).abs() <= 1.,
            "sync button bounds: {bounds:?}"
        );
    }
    println!(
        "Device sync dialog: {}x{}, full-width buttons",
        card.width(),
        card.height()
    );
    sync_dialog.close();
    glib::timeout_future(Duration::from_millis(400)).await;
    dialog.close();
    glib::timeout_future(Duration::from_millis(400)).await;
    item_dialog::ItemDialog::new_create(&window, |_| {});
    glib::timeout_future(Duration::from_millis(500)).await;
    let dialog = window.visible_dialog().expect("item dialog");
    let card = dialog.child().unwrap();
    let initial_height = card.height();
    let title = descendants(&card)
        .into_iter()
        .find_map(|widget| {
            widget
                .downcast::<gtk4::Label>()
                .ok()
                .filter(|label| label.has_css_class("modal-header-title"))
        })
        .unwrap();
    let font = title
        .layout()
        .iter()
        .run()
        .unwrap()
        .item()
        .analysis()
        .font()
        .describe();
    assert_eq!(
        font.family().as_deref(),
        Some("Inter Variable"),
        "bundled font fell back to {font}"
    );
    println!("Rendered title font: {font}");
    for widget in descendants(&card).into_iter().filter(|w| {
        w.has_css_class("proton-field")
            || w.has_css_class("modal-header")
            || w.has_css_class("cta-add-button")
    }) {
        println!(
            "New code layout: {:?} {:?}",
            widget.css_classes(),
            widget.compute_bounds(&card)
        );
    }
    capture(&card, &window, &format!("/tmp/proton-{tag}-add.png"));
    let advanced = descendants(&dialog)
        .into_iter()
        .find(|widget| widget.has_css_class("advanced-toggle-btn"))
        .unwrap()
        .downcast::<gtk4::Button>()
        .unwrap();
    advanced.emit_clicked();
    glib::timeout_future(Duration::from_millis(100)).await;
    let intermediate_height = card.height();
    glib::timeout_future(Duration::from_millis(400)).await;
    let expanded_height = card.height();
    assert!(
        expanded_height > initial_height,
        "dialog did not grow: {initial_height} -> {expanded_height}"
    );
    assert!(
        intermediate_height > initial_height && intermediate_height < expanded_height,
        "dialog did not animate: {initial_height} -> {intermediate_height} -> {expanded_height}"
    );
    let save = descendants(&dialog)
        .into_iter()
        .find_map(|widget| {
            widget
                .downcast::<gtk4::Button>()
                .ok()
                .filter(|button| button.label().as_deref() == Some("Save code"))
        })
        .unwrap();
    let bounds = save.compute_bounds(&card).unwrap();
    assert!(
        bounds.y() + bounds.height() <= expanded_height as f32,
        "Save code is clipped"
    );
    let scrolled = descendants(&dialog)
        .into_iter()
        .find_map(|widget| widget.downcast::<gtk4::ScrolledWindow>().ok())
        .unwrap();
    let adjustment = scrolled.vadjustment();
    assert!(
        adjustment.upper() <= adjustment.page_size() + 1.,
        "dialog requires scrolling"
    );
    capture(&card, &window, &format!("/tmp/proton-{tag}-advanced.png"));
    println!(
        "Advanced dialog height: {initial_height} -> {intermediate_height} -> {expanded_height}; Save code visible without scrolling"
    );
    println!("Settings persistence and theme switching: OK");
    dialog.force_close();
    css::apply_theme(&tag);
    let verifier = auth_core::PasswordComponents::wrap("test-password", &[42; 32]).unwrap();
    let unlock = unlock_view::UnlockView::new(db, verifier, |_| {});
    window.set_content(Some(&unlock.container));
    glib::timeout_future(Duration::from_millis(350)).await;
    assert!(descendants(&unlock.container).iter().any(|w| {
        w.downcast_ref::<gtk4::Label>().is_some_and(|l| l.text() == "Unlock Authenticator")
    }));
    assert!(descendants(&unlock.container).iter().any(|w| {
        w.has_css_class("unlock-icon") && w.width() == 64 && w.height() == 64
    }));
    capture_window(&window, &format!("/tmp/proton-{tag}-unlock.png"));
    app.quit();
}

fn main() -> glib::ExitCode {
    if let Some(status) = controls::run_file_chooser() {
        return status;
    }
    let report_panic = std::panic::take_hook();
    std::panic::set_hook(std::boxed::Box::new(move |info| {
        report_panic(info);
        std::process::exit(101);
    }));
    fonts::register();
    gtk4::gio::resources_register_include!("auth.gresource").unwrap();
    let app = adw::Application::builder()
        .application_id("io.github.x0arch.AuthGtk.VisualCheck")
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_startup(css::track_theme);
    app.connect_activate(|app| {
        gtk4::Settings::default()
            .unwrap()
            .set_gtk_enable_animations(false);
        let provider = gtk4::CssProvider::new();
        provider.connect_parsing_error(|_, section, error| {
            eprintln!("CSS {:?}: {}", section.start_location(), error)
        });
        let source = std::env::var("PROTON_CHECK_CSS")
            .ok()
            .map(|path| std::fs::read_to_string(path).unwrap())
            .unwrap_or_else(|| css::PROTON_CSS.into());
        provider.load_from_string(&source);
        gtk4::style_context_add_provider_for_display(
            &gtk4::gdk::Display::default().unwrap(),
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Proton Visual Check")
            .default_width(1080)
            .default_height(720)
            .build();
        window.add_css_class("main-app-window");
        css::apply_theme(&std::env::var("PROTON_CHECK_THEME").unwrap_or_else(|_| "dark".into()));
        if std::env::var_os("PROTON_CHECK_COMPONENTS_ONLY").is_some() {
            let app = app.clone();
            glib::spawn_future_local(async move {
                check_components(&app).await;
                app.quit();
            });
            return;
        }
        let toolbar = adw::ToolbarView::new();
        let (navbar, add, entry) = navbar::build();
        toolbar.add_top_bar(&navbar);
        let grid = gtk4::FlowBox::new();
        grid.add_css_class("proton-grid");
        grid.set_homogeneous(true);
        grid.set_column_spacing(12);
        grid.set_min_children_per_line(3);
        grid.set_max_children_per_line(3);
        grid.set_valign(Align::Start);
        let rows = Rc::new(std::cell::RefCell::new(Vec::new()));
        let db = auth_core::Database::open_in_memory().unwrap();
        let key = zeroize::Zeroizing::new(vec![42; 32]);
        if let Ok(theme) = std::env::var("PROTON_CHECK_THEME") {
            db.set_setting("theme", &theme).unwrap();
        }
        let toast = adw::ToastOverlay::new();
        toolbar.set_content(Some(&grid));
        let drag_overlay = gtk4::Overlay::new();
        drag_overlay.set_child(Some(&toolbar));
        window.set_content(Some(&drag_overlay));
        let drag = grid_drag::GridDrag::new(db.clone(), &rows, &grid, &toast);
        for (issuer, seconds) in [("Google", 15), ("GitHub", 9), ("Example", 4)] {
            let item = auth_core::models::AuthenticatorItem {
                payload: auth_core::models::EntryPayload {
                    id: issuer.into(),
                    name: "example@example.test".into(),
                    issuer: issuer.into(),
                    secret: "JBSWY3DPEHPK3PXP".into(),
                    note: String::new(),
                    uri: String::new(),
                    period: 30,
                    digits: 6,
                    algorithm: auth_core::models::HashAlgorithm::Sha1,
                    entry_type: auth_core::models::EntryType::Totp,
                },
                sync_metadata: None,
                local_modify_time: None,
                sort_order: 0,
            };
            db.insert_item(&item, &key).unwrap();
            let row = item_row::ItemRow::new(item);
            row.update_code("123456", "654321");
            if issuer == "Google" {
                let spinner = descendants(&row.container).into_iter()
                    .find_map(|widget| widget.downcast::<gtk4::Spinner>().ok()).unwrap();
                row.update_sync_indicator(true);
                assert!(spinner.is_spinning() && spinner.get_visible());
                row.update_sync_indicator(false);
                assert!(!spinner.is_spinning() && !spinner.get_visible());
                assert!(row.container.filter_and_highlight("goo"));
                assert!(descendants(&row.container).into_iter().any(|w| {
                    w.downcast::<gtk4::Label>().is_ok_and(|l| l.text() == "Google" && l.attributes().is_some())
                }));
                row.container.filter_and_highlight("");
            }
            row.update_progress(seconds as f64 / 30., seconds);
            grid.append(&row.container);
            drag.attach(&row);
            rows.borrow_mut().push(row);
        }
        grid.invalidate_sort();
        window.present();
        if std::env::var_os("PROTON_CHECK_STYLE_STATES").is_some() {
            glib::spawn_future_local(review_add_states(window, add, app.clone()));
            return;
        }
        let stage = Rc::new(Cell::new(0));
        let app = app.clone();
        let tag = std::env::var("PROTON_CHECK_TAG").unwrap_or_else(|_| "before".into());
        glib::timeout_add_local(Duration::from_millis(400), move || {
            match stage.get() {
                0 => backdrop(toolbar.upcast_ref(), false),
                1 => {
                    capture(&toolbar, &window, &format!("/tmp/proton-{tag}-active.png"));
                    if let Ok(path) = std::env::var("PROTON_CHECK_MAIN_SHOT") {
                        capture_window(&window, &path);
                    }
                    backdrop(toolbar.upcast_ref(), true);
                }
                2 => {
                    capture(
                        &toolbar,
                        &window,
                        &format!("/tmp/proton-{tag}-inactive.png"),
                    );
                    println!(
                        "navbar={}x{} add={}x{} search={}x{} rows={}",
                        navbar.width(),
                        navbar.height(),
                        add.width(),
                        add.height(),
                        entry.width(),
                        entry.height(),
                        rows.borrow().len()
                    );
                    assert!(entry.has_css_class("empty-search"));
                    entry.set_text("query");
                    assert!(!entry.has_css_class("empty-search"));
                    assert!(entry.icon_paintable(gtk4::EntryIconPosition::Secondary).is_some());
                    entry.emit_by_name::<()>("icon-release", &[&gtk4::EntryIconPosition::Secondary]);
                    assert!(entry.text().is_empty());
                    assert!(entry.has_css_class("empty-search"));
                    let first = rows.borrow()[0].container.parent().unwrap();
                    let last = rows.borrow()[2].container.parent().unwrap();
                    let gesture = grid
                        .observe_controllers()
                        .iter::<glib::Object>()
                        .find_map(|item| item.ok()?.downcast::<gtk4::GestureDrag>().ok())
                        .unwrap();
                    let bounds = last.compute_bounds(&grid).unwrap();
                    let x = (bounds.x() + bounds.width() / 2.) as f64;
                    let y = (bounds.y() + bounds.height() / 2.) as f64;
                    let first_bounds = first.compute_bounds(&grid).unwrap();
                    let initial_x = (first_bounds.x() + first_bounds.width() / 2.) as f64;
                    let initial_y = (first_bounds.y() + first_bounds.height() / 2.) as f64;
                    let begin = || gesture.emit_by_name::<()>("drag-begin", &[&initial_x, &initial_y]);
                    let move_to_last = || gesture.emit_by_name::<()>("drag-update", &[&(x-initial_x), &(y-initial_y)]);
                    begin();
                    move_to_last();
                    move_to_last();
                    assert_eq!(
                        rows.borrow()
                            .iter()
                            .map(|row| row.item.borrow().id().to_string())
                            .collect::<Vec<_>>(),
                        ["GitHub", "Example", "Google"]
                    );
                    assert_eq!(
                        db.list_items(&key)
                            .unwrap()
                            .iter()
                            .map(|item| item.id())
                            .collect::<Vec<_>>(),
                        ["Google", "GitHub", "Example"]
                    );
                    gesture.emit_by_name::<()>("drag-update", &[&0f64, &0f64]);
                    assert_eq!(
                        rows.borrow()
                            .iter()
                            .map(|row| row.item.borrow().id().to_string())
                            .collect::<Vec<_>>(),
                        ["Google", "GitHub", "Example"]
                    );
                    move_to_last();
                    drag.cancel();
                    assert_eq!(
                        rows.borrow()
                            .iter()
                            .map(|row| row.item.borrow().id().to_string())
                            .collect::<Vec<_>>(),
                        ["Google", "GitHub", "Example"]
                    );
                    begin();
                    move_to_last();
                    gesture.emit_by_name::<()>("drag-end", &[&(x-initial_x), &(y-initial_y)]);
                    assert_eq!(
                        db.list_items(&key)
                            .unwrap()
                            .iter()
                            .map(|item| item.id())
                            .collect::<Vec<_>>(),
                        ["GitHub", "Example", "Google"]
                    );
                    println!("Drag preview, repeated hover, cancel, drop and saved order: OK");
                    glib::spawn_future_local(check_dialogs(
                        window.clone(),
                        db.clone(),
                        key.clone(),
                        app.clone(),
                        tag.clone(),
                    ));
                    return glib::ControlFlow::Break;
                }
                _ => unreachable!(),
            }
            stage.set(stage.get() + 1);
            glib::ControlFlow::Continue
        });
    });
    app.run()
}

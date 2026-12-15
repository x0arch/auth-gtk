use auth_core::app_lock::{UnlockOutcome, verify_unlock};
use auth_core::{Database, PasswordComponents};
use gtk4::prelude::*;
use gtk4::{Align, Box, Button, Image, Label, Orientation, Overlay, PasswordEntry, glib};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

pub struct UnlockView {
    pub container: gtk4::Box,
}

impl UnlockView {
    pub fn new(
        db: Database,
        verifier: PasswordComponents,
        on_done: impl Fn(zeroize::Zeroizing<Vec<u8>>) + 'static,
    ) -> Self {
        let container = Box::new(Orientation::Vertical, 0);
        container.add_css_class("unlock-view-root");
        container.set_focusable(true);
        container.set_hexpand(true);
        container.set_vexpand(true);
        container.set_halign(Align::Fill);
        container.set_valign(Align::Fill);

        let overlay = Overlay::new();
        overlay.set_hexpand(true);
        overlay.set_vexpand(true);

        let content = Box::new(Orientation::Vertical, 0);
        content.set_halign(Align::Center);
        content.set_valign(Align::Center);
        content.set_hexpand(true);
        content.set_vexpand(true);
        content.set_margin_start(24);
        content.set_margin_end(24);
        content.set_margin_top(24);
        content.set_margin_bottom(24);

        let icon = Image::from_resource("/io/github/x0arch/AuthGtk/orbit-unlock.svg");
        icon.set_pixel_size(64);
        icon.add_css_class("unlock-icon");
        icon.set_halign(Align::Center);
        icon.set_margin_bottom(24);

        let title = Label::new(Some("Unlock Authenticator"));
        title.add_css_class("unlock-title");
        title.set_halign(Align::Center);
        title.set_justify(gtk4::Justification::Center);
        title.set_margin_bottom(24);
        crate::controls::line_height(&title, 40);

        let form = Box::new(Orientation::Vertical, 0);
        form.set_halign(Align::Center);
        form.set_width_request(352);

        let header_box = Box::new(Orientation::Vertical, 2);
        header_box.set_halign(Align::Center);
        header_box.set_margin_bottom(12);

        let subtitle = Label::new(Some("Enter your password:"));
        subtitle.add_css_class("unlock-subtitle");
        subtitle.set_halign(Align::Center);
        subtitle.set_justify(gtk4::Justification::Center);
        crate::controls::line_height(&subtitle, 23);

        let error_title = Label::new(Some("Could not unlock Authenticator."));
        error_title.add_css_class("unlock-error-title");
        error_title.set_halign(Align::Center);
        error_title.set_justify(gtk4::Justification::Center);
        error_title.set_wrap(true);
        error_title.set_visible(false);
        crate::controls::line_height(&error_title, 23);

        let recovery_hint = Label::new(Some(
            "Check your password. If it is correct, restore your accounts from a backup.",
        ));
        recovery_hint.add_css_class("unlock-error-subtitle");
        recovery_hint.set_halign(Align::Center);
        recovery_hint.set_justify(gtk4::Justification::Center);
        recovery_hint.set_wrap(true);
        recovery_hint.set_max_width_chars(56);
        recovery_hint.set_visible(false);
        crate::controls::line_height(&recovery_hint, 17);

        header_box.append(&subtitle);
        header_box.append(&error_title);
        header_box.append(&recovery_hint);

        let password_entry = PasswordEntry::builder()
            .show_peek_icon(true)
            .hexpand(true)
            .build();
        password_entry.add_css_class("unlock-password-entry");
        crate::controls::style_password_entry(&password_entry);
        password_entry.update_property(&[gtk4::accessible::Property::Label("Enter your password")]);
        password_entry.connect_map(|entry| {
            entry.grab_focus();
        });

        let unlock_btn = Button::builder()
            .label("Unlock")
            .hexpand(true)
            .halign(Align::Fill)
            .css_classes(["cta-add-button", "unlock-submit-btn"])
            .margin_top(24)
            .build();
        unlock_btn.set_cursor_from_name(Some("pointer"));

        form.append(&header_box);
        form.append(&password_entry);
        form.append(&unlock_btn);

        content.append(&icon);
        content.append(&title);
        content.append(&form);
        overlay.set_child(Some(&content));

        // Bottom danger toast banner matching Proton's .notification--error
        let toast_box = Box::new(Orientation::Horizontal, 10);
        toast_box.add_css_class("unlock-danger-toast");
        toast_box.set_halign(Align::Center);
        toast_box.set_valign(Align::End);
        toast_box.set_margin_start(16);
        toast_box.set_margin_end(16);
        toast_box.set_margin_bottom(24);
        toast_box.set_visible(false);

        let toast_icon = Image::from_icon_name("dialog-warning-symbolic");
        toast_icon.set_pixel_size(16);
        toast_icon.set_valign(Align::Center);

        let toast_label = Label::new(None);
        toast_label.set_wrap(true);
        toast_label.set_max_width_chars(38);
        toast_label.set_xalign(0.);
        toast_label.set_hexpand(true);
        toast_label.set_valign(Align::Center);
        crate::controls::line_height(&toast_label, 20);

        let toast_close = Button::builder()
            .label("×")
            .css_classes(["unlock-danger-toast-close"])
            .valign(Align::Center)
            .tooltip_text("Close notification")
            .build();
        toast_close.set_cursor_from_name(Some("pointer"));

        toast_box.append(&toast_icon);
        toast_box.append(&toast_label);
        toast_box.append(&toast_close);
        overlay.add_overlay(&toast_box);

        container.append(&overlay);

        let toast_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let toast_close_box = toast_box.downgrade();
        let toast_close_timer = toast_timer.clone();
        toast_close.connect_clicked(move |_| {
            if let Some(id) = toast_close_timer.borrow_mut().take() {
                id.remove();
            }
            if let Some(toast) = toast_close_box.upgrade() {
                toast.set_visible(false);
            }
        });

        // Clicking empty background blurs the password field to match Proton's unfocused field state.
        let click_container = container.downgrade();
        let click_entry = password_entry.downgrade();
        let click_btn = unlock_btn.downgrade();
        let click_toast = toast_box.downgrade();
        let bg_click = gtk4::GestureClick::new();
        bg_click.set_button(gtk4::gdk::BUTTON_PRIMARY);
        bg_click.connect_pressed(move |_, _, x, y| {
            let Some(container) = click_container.upgrade() else {
                return;
            };
            let point = gtk4::graphene::Point::new(x as f32, y as f32);
            for widget_opt in [
                click_entry.upgrade().map(|w| w.upcast::<gtk4::Widget>()),
                click_btn.upgrade().map(|w| w.upcast::<gtk4::Widget>()),
                click_toast
                    .upgrade()
                    .filter(|w| w.is_visible())
                    .map(|w| w.upcast::<gtk4::Widget>()),
            ] {
                if let Some(widget) = widget_opt {
                    if widget
                        .compute_bounds(&container)
                        .is_some_and(|bounds| bounds.contains_point(&point))
                    {
                        return;
                    }
                }
            }
            container.grab_focus();
        });
        container.add_controller(bg_click);

        let on_done_rc = Rc::new(on_done);
        let subtitle_weak = subtitle.downgrade();
        let err_title_weak = error_title.downgrade();
        let recovery_hint_weak = recovery_hint.downgrade();
        let pass_weak = password_entry.downgrade();
        let button_weak = unlock_btn.downgrade();
        let toast_weak = toast_box.downgrade();
        let toast_label_weak = toast_label.downgrade();

        let do_unlock = move || {
            if let (Some(entry), Some(button)) = (pass_weak.upgrade(), button_weak.upgrade()) {
                if !button.is_sensitive() {
                    return;
                }
                let password = entry.text().to_string();
                if password.is_empty() {
                    entry.grab_focus();
                    return;
                }
                button.set_sensitive(false);
                button.set_label("Unlocking…");
                let db = db.clone();
                let verifier = verifier.clone();
                let on_done = on_done_rc.clone();
                let subtitle_weak = subtitle_weak.clone();
                let err_title_weak = err_title_weak.clone();
                let recovery_hint_weak = recovery_hint_weak.clone();
                let toast_weak = toast_weak.clone();
                let toast_label_weak = toast_label_weak.clone();
                let toast_timer = toast_timer.clone();
                glib::spawn_future_local(async move {
                    let result =
                        gtk4::gio::spawn_blocking(move || verify_unlock(&db, &verifier, &password))
                            .await;
                    entry.set_text("");
                    let retry_after = match result {
                        Ok(Ok(UnlockOutcome::Unlocked(key))) => {
                            if let Some(id) = toast_timer.borrow_mut().take() {
                                id.remove();
                            }
                            on_done(key);
                            return;
                        }
                        Ok(Ok(UnlockOutcome::Rejected { retry_after })) => retry_after,
                        _ => Duration::from_secs(1),
                    };

                    if let Some(subtitle) = subtitle_weak.upgrade() {
                        subtitle.set_visible(false);
                    }
                    if let Some(title) = err_title_weak.upgrade() {
                        title.set_visible(true);
                    }
                    if let Some(hint) = recovery_hint_weak.upgrade() {
                        hint.set_visible(true);
                    }
                    if let (Some(toast), Some(label)) =
                        (toast_weak.upgrade(), toast_label_weak.upgrade())
                    {
                        label.set_text(&format!("Try again in {} s.", retry_after.as_secs()));
                        toast.set_visible(true);
                        if let Some(previous) = toast_timer.borrow_mut().take() {
                            previous.remove();
                        }
                        let hide_toast = toast.downgrade();
                        let timer_ref = toast_timer.clone();
                        let source = glib::timeout_add_local_once(retry_after, move || {
                            *timer_ref.borrow_mut() = None;
                            if let Some(toast) = hide_toast.upgrade() {
                                toast.set_visible(false);
                            }
                        });
                        *toast_timer.borrow_mut() = Some(source);
                    }
                    button.set_label("Please wait…");
                    glib::timeout_future(retry_after).await;
                    button.set_label("Unlock");
                    button.set_sensitive(true);
                });
            }
        };

        let do_unlock_clone = do_unlock.clone();
        unlock_btn.connect_clicked(move |_| {
            do_unlock();
        });

        password_entry.connect_activate(move |_| {
            do_unlock_clone();
        });

        Self { container }
    }
}

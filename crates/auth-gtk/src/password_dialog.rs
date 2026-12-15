use gtk4::{Align, Box, Button, Label, Orientation, gio, glib, prelude::*};
use libadwaita::{self as adw, prelude::*};
use std::{cell::RefCell, rc::Rc, sync::Arc};

pub fn show<W, F>(
    parent: &W,
    title: &str,
    description: &str,
    confirm: bool,
    submit: F,
    on_success: impl Fn() + 'static,
) -> adw::Dialog
where
    W: IsA<gtk4::Widget>,
    F: Fn(String) -> Result<(), String> + Send + Sync + 'static,
{
    show_inner(
        parent,
        title,
        description,
        confirm,
        false,
        submit,
        on_success,
    )
}

pub fn show_app_lock<W, F>(
    parent: &W,
    create: bool,
    submit: F,
    on_success: impl Fn() + 'static,
) -> adw::Dialog
where
    W: IsA<gtk4::Widget>,
    F: Fn(String) -> Result<(), String> + Send + Sync + 'static,
{
    show_inner(
        parent,
        if create {
            "Create password"
        } else {
            "Confirm password"
        },
        if create {
            "You will need this password to unlock Authenticator every time it restarts."
        } else {
            ""
        },
        create,
        true,
        submit,
        on_success,
    )
}

fn show_inner<W, F>(
    parent: &W,
    title: &str,
    description: &str,
    confirm: bool,
    app_lock: bool,
    submit: F,
    on_success: impl Fn() + 'static,
) -> adw::Dialog
where
    W: IsA<gtk4::Widget>,
    F: Fn(String) -> Result<(), String> + Send + Sync + 'static,
{
    let (dialog, content, title_label) = crate::controls::compact_modal(title);
    if app_lock {
        dialog.add_css_class("app-lock-dialog");
    }
    let backup_setup = confirm && !app_lock;
    if !description.is_empty() {
        let label = Label::new(Some(description));
        label.set_wrap(true);
        label.set_max_width_chars(36);
        label.set_xalign(0.);
        label.set_margin_bottom(8);
        content.append(&label);
    }
    if app_lock && confirm {
        let warning = Label::new(Some(
            "Keep a backup of your accounts in case you forget this password.",
        ));
        warning.set_wrap(true);
        warning.set_max_width_chars(36);
        warning.set_xalign(0.);
        warning.add_css_class("password-warning");
        content.append(&warning);
    }
    let password = crate::controls::compact_password("Password");
    if app_lock && !confirm {
        password.set_margin_top(16);
    } else if backup_setup {
        password.set_margin_top(1);
    }
    content.append(&password);
    let confirmation = crate::controls::compact_password("Confirm password");
    confirmation.set_visible(backup_setup);
    content.append(&confirmation);
    let error = crate::controls::error_label();
    content.append(&error);
    let footer = Box::new(Orientation::Horizontal, 12);
    footer.set_margin_top(if backup_setup { 14 } else { 30 });
    footer.set_halign(Align::Fill);
    let cancel = Button::builder()
        .label("Cancel")
        .css_classes(["proton-outline-btn", "pill"])
        .build();
    let save = Button::builder()
        .label(if backup_setup {
            "Use this password"
        } else {
            "Confirm"
        })
        .css_classes(["cta-add-button"])
        .build();
    if app_lock && confirm {
        save.set_label("Create");
    }
    cancel.set_cursor_from_name(Some("pointer"));
    save.set_cursor_from_name(Some("pointer"));
    if !backup_setup {
        footer.append(&cancel);
        let space = Box::new(Orientation::Horizontal, 0);
        space.set_hexpand(true);
        footer.append(&space);
    } else {
        save.set_hexpand(true);
        save.set_sensitive(false);
        bind_matching_passwords(&password, &confirmation, &save);
    }
    footer.append(&save);
    content.append(&footer);
    let weak = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.close();
        }
    });
    let submit = Arc::new(submit);
    let on_success = Rc::new(on_success);
    let weak = dialog.downgrade();
    let password_for_submit = password.clone();
    let confirmation_for_submit = confirmation.clone();
    let weak_content = content.downgrade();
    let created_password = Rc::new(RefCell::new(None::<String>));
    save.connect_clicked(move |save| {
        let Some(dialog) = weak.upgrade() else {
            return;
        };
        let Some(content) = weak_content.upgrade() else {
            return;
        };
        let value = password_for_submit.text().to_string();
        if value.is_empty() {
            crate::controls::show_error(&error, "Enter a password");
            return;
        }
        if app_lock && confirm {
            let mut created = created_password.borrow_mut();
            match created.as_ref() {
                None => {
                    *created = Some(value);
                    title_label.set_text("Confirm password");
                    save.set_label("Confirm");
                    password_for_submit.set_text("");
                    password_for_submit.grab_focus();
                    error.set_visible(false);
                    return;
                }
                Some(first) if first != &value => {
                    crate::controls::show_error(&error, "Passwords do not match");
                    return;
                }
                Some(_) => {}
            }
        }
        if confirm && !app_lock && value != confirmation_for_submit.text() {
            crate::controls::show_error(&error, "Passwords do not match");
            return;
        }
        error.set_visible(false);
        dialog.set_can_close(false);
        content.set_sensitive(false);
        save.set_label("Please wait…");
        let submit = submit.clone();
        let on_success = on_success.clone();
        let error = error.clone();
        let content = content.clone();
        let save = save.clone();
        let password = password_for_submit.clone();
        let confirmation = confirmation_for_submit.clone();
        let created_password = created_password.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || submit(value))
                .await
                .unwrap_or_else(|_| Err("Could not complete the operation".into()));
            dialog.set_can_close(true);
            content.set_sensitive(true);
            save.set_label(if backup_setup {
                "Use this password"
            } else {
                "Confirm"
            });
            match result {
                Ok(()) => {
                    created_password.borrow_mut().take();
                    password.set_text("");
                    confirmation.set_text("");
                    on_success();
                    dialog.close();
                }
                Err(message) => crate::controls::show_error(&error, &message),
            }
        });
    });
    let submit_button = save.clone();
    password.connect_activate(move |_| {
        submit_button.emit_clicked();
    });
    confirmation.connect_activate(move |_| {
        save.emit_clicked();
    });
    crate::controls::present_modal(&dialog, parent);
    password.grab_focus();
    dialog
}

pub fn bind_matching_passwords(
    password: &gtk4::PasswordEntry,
    confirmation: &gtk4::PasswordEntry,
    submit: &Button,
) {
    for entry in [password, confirmation] {
        let password = password.downgrade();
        let confirmation = confirmation.downgrade();
        let submit = submit.downgrade();
        entry.connect_changed(move |_| {
            if let (Some(password), Some(confirmation), Some(submit)) =
                (password.upgrade(), confirmation.upgrade(), submit.upgrade())
            {
                submit.set_sensitive(
                    !password.text().trim().is_empty() && password.text() == confirmation.text(),
                );
            }
        });
    }
}

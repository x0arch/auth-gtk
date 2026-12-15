use auth_core::models::{AuthenticatorItem, EntryPayload, EntryType, HashAlgorithm};
use gtk4::prelude::*;
use gtk4::{Align, Box, Button, Entry, Label, Orientation};
use libadwaita::prelude::*;

pub enum ItemDialogResult {
    Save(AuthenticatorItem),
}

pub struct ItemDialog;

impl ItemDialog {
    pub fn new_create<W, F>(parent: &W, on_result: F)
    where
        W: IsA<gtk4::Widget>,
        F: Fn(ItemDialogResult) + 'static,
    {
        Self::build_dialog(parent, None, on_result);
    }

    pub fn new_edit<W, F>(parent: &W, item: AuthenticatorItem, on_result: F)
    where
        W: IsA<gtk4::Widget>,
        F: Fn(ItemDialogResult) + 'static,
    {
        Self::build_dialog(parent, Some(item), on_result);
    }

    fn build_dialog<W, F>(parent: &W, existing_item: Option<AuthenticatorItem>, on_result: F)
    where
        W: IsA<gtk4::Widget>,
        F: Fn(ItemDialogResult) + 'static,
    {
        let is_edit = existing_item.is_some();
        let title_text = if is_edit { "Edit code" } else { "New code" };

        let (dialog, content) = crate::controls::modal(title_text, 480);

        // Field 1: Title
        let name_box = Box::new(Orientation::Vertical, 0);
        name_box.add_css_class("proton-field");
        let name_lbl = Label::new(Some("Title"));
        name_lbl.set_halign(Align::Start);
        name_lbl.add_css_class("modal-field-label");
        let name_entry = Entry::new();
        name_entry.add_css_class("modal-field-entry");
        name_entry.set_placeholder_text(Some("Title, account, or label"));
        if let Some(ref it) = existing_item {
            name_entry.set_text(&it.payload.name);
        }
        name_box.append(&name_lbl);
        name_box.append(&name_entry);
        crate::controls::bind_field(&name_entry, &name_box);
        let name_error = crate::controls::field_error(&name_entry, &name_box);
        content.append(&name_box);
        dialog.set_focus(Some(&name_entry));

        // Field 2: Secret
        let secret_box = Box::new(Orientation::Vertical, 0);
        secret_box.add_css_class("proton-field");
        let secret_lbl = Label::new(Some("Secret"));
        secret_lbl.set_halign(Align::Start);
        secret_lbl.add_css_class("modal-field-label");
        let secret_entry = Entry::new();
        secret_entry.add_css_class("modal-field-entry");
        secret_entry.set_placeholder_text(Some("Secret key"));
        if let Some(ref it) = existing_item {
            secret_entry.set_text(&it.payload.secret);
        }
        secret_box.append(&secret_lbl);
        secret_box.append(&secret_entry);
        crate::controls::bind_field(&secret_entry, &secret_box);
        let secret_error = crate::controls::field_error(&secret_entry, &secret_box);
        content.append(&secret_box);

        // Field 3: Issuer
        let issuer_box = Box::new(Orientation::Vertical, 0);
        issuer_box.add_css_class("proton-field");
        let issuer_lbl = Label::new(Some("Issuer"));
        issuer_lbl.set_halign(Align::Start);
        issuer_lbl.add_css_class("modal-field-label");
        let issuer_entry = Entry::new();
        issuer_entry.add_css_class("modal-field-entry");
        issuer_entry.set_placeholder_text(Some("Issuer"));
        if let Some(ref it) = existing_item {
            issuer_entry.set_text(&it.payload.issuer);
        }
        issuer_box.append(&issuer_lbl);
        issuer_box.append(&issuer_entry);
        crate::controls::bind_field(&issuer_entry, &issuer_box);
        content.append(&issuer_box);

        // Expandable "Advanced options" section
        let advanced_content = Box::new(Orientation::Horizontal, 8);
        advanced_content.append(&Label::new(Some("Advanced options")));
        let advanced_plus = gtk4::Image::from_resource("/io/github/x0arch/AuthGtk/plus.svg");
        advanced_plus.set_pixel_size(16);
        advanced_content.append(&advanced_plus);
        let advanced_btn = Button::builder()
            .child(&advanced_content)
            .halign(Align::Start)
            .css_classes(["advanced-toggle-btn"])
            .build();
        advanced_btn.set_cursor_from_name(Some("pointer"));
        content.append(&advanced_btn);

        let advanced_box = Box::new(Orientation::Vertical, 16);
        advanced_box.add_css_class("advanced-options");
        let advanced_revealer = gtk4::Revealer::builder()
            .transition_type(gtk4::RevealerTransitionType::SlideDown)
            .transition_duration(220)
            .visible(false)
            .child(&advanced_box)
            .build();

        let totp_fields = Box::new(Orientation::Vertical, 16);
        let initial_digits = existing_item
            .as_ref()
            .map(|item| item.payload.digits)
            .unwrap_or(6);
        let digits_dropdown = crate::controls::select(
            &["6", "7", "8"],
            initial_digits.saturating_sub(6).min(2),
            54,
        );
        totp_fields.append(&crate::controls::inline_row("Digits", &digits_dropdown));
        let existing_period = existing_item
            .as_ref()
            .map(|item| item.payload.period)
            .unwrap_or(30);
        let mut period_values = vec![30u32, 60u32];
        let mut period_labels = vec!["30 seconds".to_string(), "60 seconds".to_string()];
        let initial_period_idx = if existing_period == 30 {
            0
        } else if existing_period == 60 {
            1
        } else {
            period_values.push(existing_period);
            period_labels.push(format!("{existing_period} seconds"));
            2
        };
        let period_label_refs: Vec<&str> = period_labels.iter().map(String::as_str).collect();
        let period_dropdown = crate::controls::select(&period_label_refs, initial_period_idx, 122);
        totp_fields.append(&crate::controls::inline_row(
            "Time interval",
            &period_dropdown,
        ));
        let initial_algorithm = match existing_item.as_ref().map(|item| item.payload.algorithm) {
            Some(HashAlgorithm::Sha256) => 1,
            Some(HashAlgorithm::Sha512) => 2,
            _ => 0,
        };
        let algorithm_choice =
            crate::controls::segmented(&["SHA1", "SHA256", "SHA512"], initial_algorithm);
        totp_fields.append(&crate::controls::inline_row(
            "Algorithm",
            &algorithm_choice.container,
        ));
        advanced_box.append(&totp_fields);
        let initial_type = u32::from(
            existing_item
                .as_ref()
                .map(|item| item.payload.entry_type == EntryType::Steam)
                .unwrap_or(false),
        );
        let type_choice = crate::controls::segmented(&["TOTP", "STEAM"], initial_type);
        totp_fields.set_visible(initial_type == 0);
        let totp_visibility = totp_fields.clone();
        type_choice.buttons[1]
            .connect_toggled(move |button| totp_visibility.set_visible(!button.is_active()));
        advanced_box.append(&crate::controls::inline_row("Type", &type_choice.container));
        content.append(&advanced_revealer);
        advanced_btn.connect_clicked(move |button| {
            advanced_revealer.set_visible(true);
            advanced_revealer.set_reveal_child(true);
            button.set_visible(false);
        });

        // Bottom bar with the primary "Save code" button aligned right
        let footer = Box::new(Orientation::Horizontal, 0);
        footer.set_margin_top(20);

        let save_btn = Button::builder()
            .label("Save code")
            .css_classes(["cta-add-button"])
            .halign(Align::End)
            .hexpand(true)
            .build();
        footer.append(&save_btn);
        content.append(&footer);

        let dialog_weak = dialog.downgrade();
        let on_result_rc = std::rc::Rc::new(on_result);

        save_btn.connect_clicked(move |_| {
            let name = name_entry.text().trim().to_string();
            let entry_type = if type_choice.selected.get() == 1 {
                EntryType::Steam
            } else {
                EntryType::Totp
            };
            let raw_secret = secret_entry
                .text()
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>();
            let secret = if entry_type == EntryType::Steam {
                raw_secret
            } else {
                raw_secret.to_uppercase()
            };
            let issuer = issuer_entry.text().to_string();

            if name.is_empty() {
                crate::controls::show_field_error(&name_box, &name_error, "Title cannot be empty");
            }
            if secret.is_empty() {
                crate::controls::show_field_error(
                    &secret_box,
                    &secret_error,
                    "Secret cannot be empty",
                );
            }
            if name.is_empty() || secret.is_empty() {
                return;
            }

            let digits = if entry_type == EntryType::Steam {
                5
            } else {
                match digits_dropdown.selected() {
                    1 => 7,
                    2 => 8,
                    _ => 6,
                }
            };

            let period = if entry_type == EntryType::Steam {
                30
            } else {
                period_values
                    .get(period_dropdown.selected() as usize)
                    .copied()
                    .unwrap_or(30)
            };

            let algorithm = match algorithm_choice.selected.get() {
                1 => HashAlgorithm::Sha256,
                2 => HashAlgorithm::Sha512,
                _ => HashAlgorithm::Sha1,
            };

            let uri = if entry_type == EntryType::Steam {
                format!("steam://{secret}")
            } else {
                format!(
                    "otpauth://totp/{}:{}?secret={}&issuer={}&algorithm={}&digits={}&period={}",
                    urlencoding::encode(&issuer),
                    urlencoding::encode(&name),
                    urlencoding::encode(&secret),
                    urlencoding::encode(&issuer),
                    algorithm.as_str(),
                    digits,
                    period
                )
            };

            if auth_core::AuthenticatorClient::new()
                .entry_from_uri(uri.clone())
                .is_err()
            {
                crate::controls::show_field_error(
                    &secret_box,
                    &secret_error,
                    "Enter a valid secret key",
                );
                return;
            }
            let item = if let Some(mut existing) = existing_item.clone() {
                existing.local_modify_time = Some(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs() as i64,
                );
                if let Some(meta) = existing.sync_metadata.as_mut() {
                    meta.state = auth_core::SyncState::PendingSync;
                }
                existing.payload.name = name;
                existing.payload.secret = secret;
                existing.payload.issuer = issuer;
                existing.payload.digits = digits;
                existing.payload.period = period;
                existing.payload.algorithm = algorithm;
                existing.payload.uri = uri;
                existing.payload.entry_type = entry_type;
                existing
            } else {
                let id = uuid::Uuid::new_v4().to_string();
                AuthenticatorItem {
                    payload: EntryPayload {
                        id,
                        name,
                        issuer,
                        secret,
                        note: String::new(),
                        uri,
                        period,
                        digits,
                        algorithm,
                        entry_type,
                    },
                    sync_metadata: None,
                    local_modify_time: Some(
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs() as i64,
                    ),
                    sort_order: 0,
                }
            };

            on_result_rc(ItemDialogResult::Save(item));

            if let Some(d) = dialog_weak.upgrade() {
                d.close();
            }
        });

        crate::controls::present_modal(&dialog, parent);
    }
}

use auth_core::{BackupError, BackupManager, Database, ImportSource};
use gtk4::{
    Align, Box, Button, FileChooserAction, FileFilter, Label, Orientation, Popover, gio, glib, prelude::*,
};
use libadwaita::prelude::*;
use std::{rc::Rc, sync::{Arc, OnceLock}};
use zeroize::Zeroizing;

use crate::{controls, password_dialog, qr_scanner::QrScanner};

const PROVIDERS: &[(&str, Option<ImportSource>)] = &[
    ("2FAS", Some(ImportSource::TwoFas)),
    ("Aegis", Some(ImportSource::Aegis)),
    ("Authy", None),
    ("Bitwarden", Some(ImportSource::Bitwarden)),
    ("Ente", Some(ImportSource::Ente)),
    ("Google", Some(ImportSource::Google)),
    ("LastPass", Some(ImportSource::LastPass)),
    ("Microsoft", None),
    (
        "Proton Authenticator",
        Some(ImportSource::ProtonAuthenticator),
    ),
    ("Proton Pass", Some(ImportSource::ProtonPass)),
];

type Payloads = Vec<(String, Option<Zeroizing<Vec<u8>>>)>;

pub fn menu(
    parent: &impl IsA<gtk4::Widget>,
    db: Database,
    key: Zeroizing<Vec<u8>>,
    imported: Rc<dyn Fn()>,
    error: &Label,
) -> Popover {
    let popover = Popover::builder()
        .has_arrow(false)
        .position(gtk4::PositionType::Bottom)
        .halign(Align::Fill)
        .css_classes(["import-menu"])
        .build();
    let list = Box::new(Orientation::Vertical, 0);
    for &(name, source) in PROVIDERS {
        let button = Button::builder().label(name).halign(Align::Fill).build();
        if let Some(label) = button.child().and_downcast::<Label>() {
            label.set_xalign(0.5);
            label.set_halign(Align::Center);
            label.set_justify(gtk4::Justification::Center);
        }
        button.set_cursor_from_name(Some("pointer"));
        let parent = parent.downgrade();
        let popup = popover.downgrade();
        let (db, key, imported, error) = (db.clone(), key.clone(), imported.clone(), error.clone());
        button.connect_clicked(move |_| {
            if let Some(popup) = popup.upgrade() {
                popup.popdown();
            }
            if let Some(parent) = parent.upgrade() {
                instructions(
                    &parent,
                    name,
                    source,
                    db.clone(),
                    key.clone(),
                    imported.clone(),
                    &error,
                );
            }
        });
        list.append(&button);
    }
    popover.set_child(Some(&list));
    popover
}

fn instructions(
    parent: &impl IsA<gtk4::Widget>,
    name: &'static str,
    source: Option<ImportSource>,
    db: Database,
    key: Zeroizing<Vec<u8>>,
    imported: Rc<dyn Fn()>,
    error: &Label,
) {
    let title = if source.is_some() {
        format!("Import codes from {name}")
    } else {
        "No export available".into()
    };
    let (dialog, content, _) = controls::compact_modal(&title);
    dialog.add_css_class("import-dialog");
    content.set_spacing(12);
    content.set_margin_bottom(30);
    let text = match source {
        Some(source) => {
            let (path, result) = match source {
                ImportSource::TwoFas => (
                    "Settings &gt; 2FAS Backup &gt; Export",
                    "This will create a 2fas file that you can use here.",
                ),
                ImportSource::Aegis => (
                    "Settings &gt; Import &amp; Export &gt; Export",
                    "This will create a Json file that you can use here.",
                ),
                ImportSource::Bitwarden | ImportSource::ProtonAuthenticator => (
                    "Settings &gt; Export",
                    "This will create a Json file that you can use here.",
                ),
                ImportSource::LastPass => (
                    "Settings &gt; Transfer accounts &gt; Export accounts to file",
                    "This will create a Json file that you can use here.",
                ),
                ImportSource::Ente => (
                    "Settings &gt; Data &gt; Export codes",
                    "Choose <b>Plain text</b>, this will create a txt file that you can use here.",
                ),
                ImportSource::Google => (
                    "Settings &gt; Transfer accounts &gt; Export accounts",
                    "This will create one or more QR codes that you can use here.",
                ),
                ImportSource::ProtonPass => (
                    "Settings &gt; Export",
                    "Choose <b>ZIP</b>, this will create a zip file that you can use here.",
                ),
            };
            format!("Please go to <b>{path}</b>.\n{result}")
        }
        None => {
            let product = if name == "Microsoft" {
                "Microsoft Authenticator"
            } else {
                name
            };
            format!(
                "Unfortunately, {product} doesn’t currently support exporting data from their app. Consider contacting {name} to request this feature.\nPlease import your data manually for now."
            )
        }
    };
    for paragraph in text.split('\n') {
        let description = Label::builder()
            .label(paragraph)
            .use_markup(true)
            .wrap(true)
            .xalign(0.)
            .build();
        description.set_max_width_chars(36);
        content.append(&description);
    }
    if source.is_some() {
        let help =
            gtk4::LinkButton::with_label("https://proton.me/support/contact", "Need more help?");
        help.set_halign(Align::Start);
        help.add_css_class("proton-help-link");
        content.append(&help);
        let import = Button::builder()
            .label("Import")
            .hexpand(true)
            .margin_top(8)
            .css_classes(["cta-add-button"])
            .build();
        import.set_cursor_from_name(Some("pointer"));
        let parent = dialog.downgrade();
        let imported_dialog = dialog.downgrade();
        let imported: Rc<dyn Fn()> = Rc::new(move || {
            imported();
            if let Some(dialog) = imported_dialog.upgrade() {
                dialog.close();
            }
        });
        let local_error = controls::error_label();
        content.append(&local_error);
        import.connect_clicked(move |_| {
            if let Some(dialog) = parent.upgrade() {
                choose_from(
                    &dialog,
                    source,
                    db.clone(),
                    key.clone(),
                    imported.clone(),
                    &local_error,
                );
            }
        });
        content.append(&import);
    }
    let close = Button::builder()
        .label("Close")
        .hexpand(true)
        .css_classes(["proton-outline-btn"])
        .build();
    close.set_cursor_from_name(Some("pointer"));
    let weak = dialog.downgrade();
    close.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.close();
        }
    });
    content.append(&close);
    error.set_visible(false);
    controls::present_modal(&dialog, parent);
}

fn choose_from(
    parent: &impl IsA<gtk4::Widget>,
    source: Option<ImportSource>,
    db: Database,
    key: Zeroizing<Vec<u8>>,
    imported: Rc<dyn Fn()>,
    error: &Label,
) {
    let (parent, error) = (parent.as_ref().clone(), error.clone());
    glib::spawn_future_local(async move {
        let Some(window) = parent.root().and_downcast::<gtk4::Window>() else {
            return;
        };
        let filter = FileFilter::new();
        filter.set_name(Some("Authenticator exports"));
        let extensions: &[&str] = match source {
            Some(ImportSource::TwoFas) => &["2fas"],
            Some(ImportSource::Aegis) => &["txt", "json"],
            Some(ImportSource::Bitwarden) => &["csv", "json"],
            Some(ImportSource::Ente) => &["txt"],
            Some(ImportSource::Google) => &["png", "jpg", "jpeg"],
            Some(ImportSource::LastPass | ImportSource::ProtonAuthenticator) => &["json"],
            Some(ImportSource::ProtonPass) => &["zip"],
            None => &["json", "2fas", "txt", "csv", "zip"],
        };
        for extension in extensions {
            filter.add_pattern(&format!("*.{extension}"));
        }
        let all_files = FileFilter::new();
        all_files.set_name(Some("All files"));
        all_files.add_pattern("*");
        let files = controls::choose_files(
            &window,
            "Import codes",
            FileChooserAction::Open,
            source == Some(ImportSource::Google),
            &[filter, all_files],
        ).await;
        if files.is_empty() {
            return;
        }
        let paths = files.iter().map(|file| file.path()).collect::<Vec<_>>();
        let result = gio::spawn_blocking(move || {
            let payloads = paths.into_iter().map(|path| {
                let Some(path) = path else {
                    return ("Non-local file".to_owned(), None);
                };
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let data = std::fs::read(path).ok().and_then(|bytes| {
                    if source == Some(ImportSource::Google) {
                        QrScanner::decode_png_bytes(&bytes).ok().map(String::into_bytes)
                    } else {
                        Some(bytes)
                    }
                });
                (name, data.map(Zeroizing::new))
            }).collect::<Payloads>();
            let result = import_payloads(&db, &key, source, &payloads, None);
            (result, db, key, payloads)
        }).await;
        let Ok((result, db, key, payloads)) = result else {
            controls::show_error(&error, "Could not import your codes");
            return;
        };
        let result_label = error.clone();
        let finish = move |summary: &ImportSummary| {
            result_label.set_visible(false);
            if summary.added + summary.updated > 0 {
                imported();
            }
            let message = summary.message();
            let window = window.clone();
            glib::idle_add_local_once(move || {
                let dialog = libadwaita::AlertDialog::new(Some("Import results"), Some(&message));
                dialog.add_response("close", "Close");
                dialog.present(Some(&window));
            });
        };
        match result {
            Ok(summary) => finish(&summary),
            Err(BackupError::PasswordRequired | BackupError::WrongPassword) => {
                let summary = Arc::new(OnceLock::new());
                let completed = summary.clone();
                password_dialog::show(
                    &parent,
                    "Enter backup password",
                    "",
                    false,
                    move |password| {
                        let report = import_payloads(&db, &key, source, &payloads, Some(&password))
                            .map_err(|problem| problem.to_string())?;
                        let _ = summary.set(report);
                        Ok(())
                    },
                    move || {
                        if let Some(report) = completed.get() {
                            finish(report);
                        }
                    },
                );
            }
            Err(problem) => controls::show_error(&error, &problem.to_string()),
        }
    });
}

#[derive(Default)]
struct ImportSummary {
    added: usize,
    updated: usize,
    skipped: usize,
    failed_files: Vec<String>,
}

impl ImportSummary {
    fn message(&self) -> String {
        let mut message = format!(
            "Added: {} · Updated: {} · Skipped entries: {}",
            self.added, self.updated, self.skipped
        );
        if self.skipped > 0 {
            message.push_str("\nSome entries were invalid or unsupported, such as HOTP.");
        }
        if !self.failed_files.is_empty() {
            message.push_str(&format!(
                "\nCould not import {} file(s): {}",
                self.failed_files.len(), self.failed_files.join(", ")
            ));
        }
        message
    }
}

fn import_payloads(
    db: &Database,
    key: &[u8],
    source: Option<ImportSource>,
    payloads: &Payloads,
    password: Option<&str>,
) -> Result<ImportSummary, BackupError> {
    let mut report = ImportSummary::default();
    let mut items = Vec::new();
    for (filename, data) in payloads {
        let Some(data) = data else {
            report.failed_files.push(filename.clone());
            continue;
        };
        match BackupManager::import_with_skips(source, data, Some(filename), password) {
            Ok((entries, skipped)) => {
                items.extend(entries);
                report.skipped += skipped;
            }
            Err(error @ (BackupError::PasswordRequired | BackupError::WrongPassword)) => {
                return Err(error);
            }
            Err(_) => report.failed_files.push(filename.clone()),
        }
    }
    if !items.is_empty() {
        (report.added, report.updated) = db.import_items_with_counts(&items, key)?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_continues_after_unreadable_and_invalid_files() {
        let db = Database::open_in_memory().unwrap();
        let key = auth_core::generate_encryption_key();
        let data = b"otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP\ninvalid entry";
        let files = vec![
            ("unreadable.txt".into(), None),
            ("bad.txt".into(), Some(Zeroizing::new(b"bad".to_vec()))),
            ("mixed.txt".into(), Some(Zeroizing::new(data.to_vec()))),
        ];
        let report = import_payloads(&db, &key, Some(ImportSource::Ente), &files, None).unwrap();
        assert_eq!((report.added, report.updated, report.skipped), (1, 0, 1));
        assert_eq!(report.failed_files, ["unreadable.txt", "bad.txt"]);
        assert_eq!(db.list_items(&key).unwrap().len(), 1);
    }
}

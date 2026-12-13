use auth_core::{BackupError, BackupManager, Database, ImportSource};
use gtk4::{
    Align, Box, Button, FileDialog, FileFilter, Label, Orientation, Popover, gio, glib, prelude::*,
};
use libadwaita::prelude::*;
use std::rc::Rc;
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

type Payloads = Vec<(String, Vec<u8>)>;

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

pub fn choose_file(
    parent: &impl IsA<gtk4::Widget>,
    db: Database,
    key: Zeroizing<Vec<u8>>,
    imported: Rc<dyn Fn()>,
    error: &Label,
) {
    choose_from(parent, None, db, key, imported, error);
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
        let mut chooser = FileDialog::builder()
            .title("Import codes")
            .modal(true);
        if let Some(folder) = controls::default_downloads_folder() {
            chooser = chooser.initial_folder(&folder);
        }
        let chooser = chooser.build();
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
        let filters = gio::ListStore::new::<FileFilter>();
        filters.append(&filter);
        let all_files = FileFilter::new();
        all_files.set_name(Some("All files"));
        all_files.add_pattern("*");
        filters.append(&all_files);
        chooser.set_filters(Some(&filters));
        let files = if source == Some(ImportSource::Google) {
            chooser
                .open_multiple_future(Some(&window))
                .await
                .map(|files| {
                    (0..files.n_items())
                        .filter_map(|i| files.item(i).and_downcast::<gio::File>())
                        .collect::<Vec<_>>()
                })
        } else {
            chooser
                .open_future(Some(&window))
                .await
                .map(|file| vec![file])
        };
        let files = match files {
            Ok(files) => files,
            Err(problem) if problem.matches(gtk4::DialogError::Dismissed) => return,
            Err(problem) => {
                controls::show_error(&error, &problem.to_string());
                return;
            }
        };
        let paths = match files
            .iter()
            .map(|file| file.path().ok_or("Choose a local file"))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(paths) => paths,
            Err(problem) => {
                controls::show_error(&error, problem);
                return;
            }
        };
        let payloads = gio::spawn_blocking(move || -> Result<Payloads, String> {
            paths
                .into_iter()
                .map(|path| {
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    let data = std::fs::read(path)
                        .map_err(|_| "Could not read this backup file".to_string())?;
                    let data = if source == Some(ImportSource::Google) {
                        QrScanner::decode_png_bytes(&data)?.into_bytes()
                    } else {
                        data
                    };
                    Ok((name, data))
                })
                .collect()
        })
        .await;
        let payloads = match payloads {
            Ok(Ok(payloads)) => payloads,
            Ok(Err(problem)) => {
                controls::show_error(&error, &problem);
                return;
            }
            Err(_) => {
                controls::show_error(&error, "Could not read this backup file");
                return;
            }
        };
        let pending = payloads.clone();
        let parsed = gio::spawn_blocking(move || parse_payloads(source, &pending, None)).await;
        match parsed {
            Ok(Ok(items)) => {
                let result = gio::spawn_blocking(move || db.import_items(&items, &key)).await;
                match result {
                    Ok(Ok(_)) => {
                        error.set_visible(false);
                        imported();
                    }
                    Ok(Err(problem)) => controls::show_error(&error, &problem.to_string()),
                    Err(_) => controls::show_error(&error, "Could not import your codes"),
                }
            }
            Ok(Err(BackupError::PasswordRequired | BackupError::WrongPassword)) => {
                let success_error = error.clone();
                password_dialog::show(
                    &parent,
                    "Enter backup password",
                    "",
                    false,
                    move |password| {
                        let items = parse_payloads(source, &payloads, Some(&password))
                            .map_err(|_| "Invalid password or corrupted backup".to_string())?;
                        db.import_items(&items, &key)
                            .map(|_| ())
                            .map_err(|problem| problem.to_string())
                    },
                    move || {
                        success_error.set_visible(false);
                        imported();
                    },
                );
            }
            Ok(Err(problem)) => controls::show_error(&error, &problem.to_string()),
            Err(_) => controls::show_error(&error, "Could not import your codes"),
        }
    });
}

fn parse_payloads(
    source: Option<ImportSource>,
    payloads: &Payloads,
    password: Option<&str>,
) -> Result<Vec<auth_core::AuthenticatorItem>, BackupError> {
    let mut items = Vec::new();
    for (filename, data) in payloads {
        let parsed = match source {
            Some(source) => BackupManager::import_from(source, data, Some(filename), password)?,
            None => BackupManager::import_data(data, Some(filename), password)?,
        };
        items.extend(parsed);
    }
    Ok(items)
}

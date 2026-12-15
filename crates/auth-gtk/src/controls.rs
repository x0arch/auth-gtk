use gtk4::{Align, Box, DropDown, Label, Orientation, StringList, ToggleButton, prelude::*};
use libadwaita::prelude::*;
use std::{cell::Cell, rc::Rc};

pub fn modal(title: &str, width: i32) -> (libadwaita::Dialog, Box) {
    let (dialog, content, _) = build_modal(title, width, false);
    (dialog, content)
}

fn build_modal(title: &str, width: i32, compact: bool) -> (libadwaita::Dialog, Box, Label) {
    let margin = if compact { 24 } else { 32 };
    let dialog = libadwaita::Dialog::builder()
        .content_width(width)
        .follows_content_size(true)
        .build();
    dialog.add_css_class("modal-window");
    if compact {
        dialog.add_css_class("compact-dialog");
    }
    let card = Box::new(Orientation::Vertical, 0);
    card.add_css_class("modal-card");
    card.set_size_request(width, -1);
    let header = Box::new(Orientation::Horizontal, 12);
    header.add_css_class("modal-header");
    header.set_margin_start(margin);
    header.set_margin_end(margin);
    header.set_margin_top(margin);
    header.set_margin_bottom(14);
    let label = Label::new(Some(title));
    label.add_css_class("modal-header-title");
    label.set_halign(Align::Fill);
    label.set_valign(Align::Start);
    label.set_margin_top(4);
    label.set_xalign(0.);
    label.set_hexpand(true);
    label.set_wrap(true);
    label.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    label.set_max_width_chars(((width - 112) / 14).clamp(8, 24));
    if title.is_empty() {
        label.set_visible(false);
        header.set_halign(Align::End);
        dialog.add_css_class("header-icon-only");
    }
    header.append(&label);
    let close_icon = gtk4::Image::from_resource("/io/github/x0arch/AuthGtk/close.svg");
    close_icon.set_pixel_size(16);
    let close = gtk4::Button::builder()
        .child(&close_icon)
        .css_classes(["modal-close-btn"])
        .valign(Align::Start)
        .tooltip_text("Close")
        .build();
    close.set_cursor_from_name(Some("pointer"));
    let weak = dialog.downgrade();
    close.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.close();
        }
    });
    header.append(&close);
    card.append(&header);
    let content = Box::new(Orientation::Vertical, 8);
    content.set_margin_start(margin);
    content.set_margin_end(margin);
    content.set_margin_bottom(margin);
    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .propagate_natural_height(true)
        .child(&content)
        .build();
    card.append(&scrolled);
    dialog.set_child(Some(&card));
    let header = header.downgrade();
    let scrolled = scrolled.downgrade();
    let last_limit = Rc::new(Cell::new(-1));
    let update_limit = {
        let header = header.clone();
        let scrolled = scrolled.clone();
        let last_limit = last_limit.clone();
        Rc::new(move |dialog: &libadwaita::Dialog| {
            if let (Some(root), Some(header), Some(scrolled)) =
                (dialog.root(), header.upgrade(), scrolled.upgrade())
            {
                let header_height = header.measure(Orientation::Vertical, width).1;
                // The original modal leaves 3.5em (49px) above and below itself.
                let limit = (root.height() - 98 - header_height).max(1);
                if last_limit.replace(limit) != limit {
                    scrolled.set_max_content_height(limit);
                }
            }
        })
    };
    let root_signals: Rc<
        std::cell::RefCell<
            Vec<(
                gtk4::glib::WeakRef<gtk4::glib::Object>,
                gtk4::glib::SignalHandlerId,
            )>,
        >,
    > = Rc::new(std::cell::RefCell::new(Vec::new()));
    let disconnect_root = {
        let root_signals = root_signals.clone();
        Rc::new(move || {
            for (obj, id) in root_signals.borrow_mut().drain(..) {
                if let Some(obj) = obj.upgrade() {
                    obj.disconnect(id);
                }
            }
        })
    };
    let attach_root = {
        let root_signals = root_signals.clone();
        let disconnect_root = disconnect_root.clone();
        let update_limit = update_limit.clone();
        Rc::new(move |dialog: &libadwaita::Dialog| {
            disconnect_root();
            update_limit(dialog);
            let Some(root) = dialog.root() else {
                return;
            };
            let queued = Rc::new(Cell::new(false));
            let schedule = {
                let weak_dialog = dialog.downgrade();
                let update_limit = update_limit.clone();
                let queued = queued.clone();
                Rc::new(move || {
                    if queued.replace(true) {
                        return;
                    }
                    let weak_dialog = weak_dialog.clone();
                    let update_limit = update_limit.clone();
                    let queued = queued.clone();
                    gtk4::glib::idle_add_local_once(move || {
                        queued.set(false);
                        if let Some(dialog) = weak_dialog.upgrade() {
                            update_limit(&dialog);
                        }
                    });
                })
            };
            if let Some(surface) = root.surface() {
                let schedule = schedule.clone();
                let id = surface.connect_layout(move |_, _, _| {
                    schedule();
                });
                root_signals
                    .borrow_mut()
                    .push((surface.upcast::<gtk4::glib::Object>().downgrade(), id));
            }
        })
    };
    {
        let attach = attach_root.clone();
        dialog.connect_root_notify(move |dialog| {
            attach(dialog);
        });
    }
    {
        let attach = attach_root;
        let update_limit = update_limit;
        let root_signals = root_signals;
        dialog.connect_map(move |dialog| {
            if root_signals.borrow().is_empty() {
                attach(dialog);
            } else {
                update_limit(dialog);
            }
        });
    }
    {
        let disconnect_root = disconnect_root;
        dialog.connect_closed(move |_| {
            disconnect_root();
        });
    }
    (dialog, content, label)
}

// Only the picker uses the portal. This process never opens the database or keyring.
const PICKER_ARG: &str = "--orbit-file-chooser";
const BACKUP_NAME: &str = "proton_authenticator_backup.json";

pub fn run_file_chooser() -> Option<gtk4::glib::ExitCode> {
    use gtk4::{gio, glib, FileDialog, FileFilter, Window};
    if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new(PICKER_ARG)) {
        return None;
    }
    let mut args = std::env::args().skip(2);
    let (Some(mode), Some(title)) = (args.next(), args.next()) else {
        return Some(glib::ExitCode::FAILURE);
    };
    // Probe in this helper so a missing portal falls back without a GTK error dialog.
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return Some(glib::ExitCode::FAILURE);
    };
    let version = bus.call_sync(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.DBus.Properties",
        "Get",
        Some(&("org.freedesktop.portal.FileChooser", "version").to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        2000,
        gio::Cancellable::NONE,
    );
    if version.is_err() || gtk4::init().is_err() {
        return Some(glib::ExitCode::FAILURE);
    }
    let dialog = FileDialog::builder().title(title).modal(true).build();
    let filters = gio::ListStore::new::<FileFilter>();
    for arg in args {
        let Ok(value) = glib::Variant::parse(Some(glib::VariantTy::new("(sa(us))").unwrap()), &arg) else {
            return Some(glib::ExitCode::FAILURE);
        };
        filters.append(&FileFilter::from_gvariant(&value));
    }
    if filters.n_items() > 0 {
        dialog.set_filters(Some(&filters));
    }
    if mode != "folder" {
        dialog.set_initial_folder(default_downloads_folder().as_ref());
    }
    let result = glib::MainContext::default().block_on(async {
        let file = match mode.as_str() {
            "save" => {
                dialog.set_initial_name(Some(BACKUP_NAME));
                dialog.save_future(Window::NONE).await
            }
            "folder" => dialog.select_folder_future(Window::NONE).await,
            "multiple" => return dialog.open_multiple_future(Window::NONE).await
                .map(|files| files.iter::<gio::File>().flatten().collect()),
            "open" => dialog.open_future(Window::NONE).await,
            _ => return Err(glib::Error::new(gio::IOErrorEnum::InvalidArgument, "Invalid action")),
        };
        file.map(|file| vec![file])
    });
    match result {
        Ok(files) => {
            for file in files {
                println!("{}", file.uri());
            }
        }
        Err(e) if e.matches(gtk4::DialogError::Dismissed) || e.matches(gtk4::DialogError::Cancelled) => {}
        Err(_) => return Some(glib::ExitCode::FAILURE),
    }
    Some(glib::ExitCode::SUCCESS)
}

// The portal rejects non-dumpable clients on some desktops. Launch a fresh
// process with only the dialog options and read back one escaped URI per line.
async fn portal_files(
    parent: &gtk4::Window,
    title: &str,
    action: gtk4::FileChooserAction,
    multiple: bool,
    filters: &[gtk4::FileFilter],
) -> Option<Vec<gtk4::gio::File>> {
    use gtk4::{gio, FileChooserAction};
    let mode = match action {
        FileChooserAction::Save => "save",
        FileChooserAction::SelectFolder => "folder",
        _ if multiple => "multiple",
        _ => "open",
    };
    let exe = std::env::current_exe().ok()?;
    let encoded: Vec<_> = filters.iter().map(|f| f.to_gvariant().print(true)).collect();
    let mut args = vec![exe.as_os_str(), PICKER_ARG.as_ref(), mode.as_ref(), title.as_ref()];
    args.extend(encoded.iter().map(|v| std::ffi::OsStr::new(v.as_str())));
    let launcher = gio::SubprocessLauncher::new(gio::SubprocessFlags::STDOUT_PIPE);
    launcher.setenv("GDK_DEBUG", "portals", true);
    let child = launcher.spawn(&args).ok()?;
    let cancel = child.clone();
    let handler = parent.connect_unmap(move |_| cancel.force_exit());
    let sensitive = parent.is_sensitive();
    parent.set_sensitive(false);
    let response = child.communicate_future(None).await;
    parent.disconnect(handler);
    parent.set_sensitive(sensitive);
    if !parent.is_mapped() {
        return Some(Vec::new());
    }
    let output = response.ok()?.0?;
    if !child.is_successful() {
        return None;
    }
    Some(std::str::from_utf8(&output).ok()?.lines().map(gio::File::for_uri).collect())
}

#[allow(deprecated)]
pub async fn choose_files(
    parent: &gtk4::Window,
    title: &str,
    action: gtk4::FileChooserAction,
    multiple: bool,
    filters: &[gtk4::FileFilter],
) -> Vec<gtk4::gio::File> {
    use gtk4::{FileChooserAction, ResponseType};
    if let Some(files) = portal_files(parent, title, action, multiple, filters).await {
        return files;
    }
    // A missing or unavailable portal must not prevent a backup or restore.
    let accept = match action {
        FileChooserAction::Save => "_Save",
        FileChooserAction::SelectFolder => "_Select",
        _ => "_Open",
    };
    let chooser = gtk4::FileChooserDialog::new(
        Some(title),
        Some(parent),
        action,
        &[("_Cancel", ResponseType::Cancel), (accept, ResponseType::Accept)],
    );
    chooser.set_modal(true);
    chooser.set_destroy_with_parent(true);
    chooser.set_default_response(ResponseType::Accept);
    if action == FileChooserAction::Open {
        chooser.set_select_multiple(multiple);
    }
    if action != FileChooserAction::SelectFolder {
        if let Some(folder) = default_downloads_folder() {
            let _ = chooser.set_current_folder(Some(&folder));
        }
    }
    if action == FileChooserAction::Save {
        chooser.set_current_name(BACKUP_NAME);
    }
    for filter in filters {
        chooser.add_filter(filter);
    }
    let mut files = Vec::new();
    if chooser.run_future().await == ResponseType::Accept {
        files.extend(chooser.files().iter::<gtk4::gio::File>().flatten());
    }
    chooser.destroy();
    files
}

pub fn default_downloads_folder() -> Option<gtk4::gio::File> {
    dirs::download_dir()
        .or_else(dirs::home_dir)
        .filter(|path| path.is_dir())
        .map(gtk4::gio::File::for_path)
}

pub fn compact_password(placeholder: &str) -> gtk4::PasswordEntry {
    let entry = gtk4::PasswordEntry::builder()
        .show_peek_icon(true)
        .hexpand(true)
        .build();
    entry.add_css_class("compact-password-entry");
    entry.set_property("placeholder-text", placeholder);
    entry.update_property(&[gtk4::accessible::Property::Label(placeholder)]);
    style_password_entry(&entry);
    entry
}

pub fn style_password_entry(entry: &gtk4::PasswordEntry) {
    let mut child = entry.first_child();
    while let Some(widget) = child {
        let next = widget.next_sibling();
        if let Ok(image) = widget.downcast::<gtk4::Image>() {
            if image.has_css_class("caps-lock-indicator") {
                // The original field has a single trailing eye control.
                image.set_visible(false);
                image.connect_visible_notify(|image| {
                    if image.get_visible() {
                        image.set_visible(false);
                    }
                });
            } else {
                let update_icon = |image: &gtk4::Image| {
                    let resource = match image.icon_name().as_deref() {
                        Some("view-reveal-symbolic") => "/io/github/x0arch/AuthGtk/eye.svg",
                        Some("view-conceal-symbolic") => "/io/github/x0arch/AuthGtk/eye-slash.svg",
                        _ => return,
                    };
                    image.set_resource(Some(resource));
                };
                update_icon(&image);
                image.connect_icon_name_notify(update_icon);
                image.add_css_class("password-peek-icon");
                image.set_cursor_from_name(Some("pointer"));
            }
        }
        child = next;
    }
}

pub fn compact_modal(title: &str) -> (libadwaita::Dialog, Box, Label) {
    build_modal(title, 392, true)
}

/// Nested sheets dim only the dialog underneath, preserving the main backdrop.
pub fn present_modal(dialog: &libadwaita::Dialog, parent: &impl IsA<gtk4::Widget>) {
    let mut ancestor = Some(parent.as_ref().clone());
    while let Some(widget) = ancestor {
        if let Ok(previous) = widget.clone().downcast::<libadwaita::Dialog>() {
            dialog.add_css_class("nested-dialog");
            previous.add_css_class("covered-dialog");
            let weak = previous.downgrade();
            dialog.connect_closed(move |_| {
                if let Some(previous) = weak.upgrade() {
                    previous.remove_css_class("covered-dialog");
                }
            });
            break;
        }
        ancestor = widget.parent();
    }
    style_text(dialog.upcast_ref(), dialog.has_css_class("delete-dialog"));
    dialog.present(Some(parent));
}

pub fn line_height(label: &Label, pixels: i32) {
    let attrs = label.attributes().unwrap_or_default();
    attrs.insert(gtk4::pango::AttrInt::new_line_height_absolute(
        pixels * gtk4::pango::SCALE,
    ));
    label.set_attributes(Some(&attrs));
}

fn style_text(widget: &gtk4::Widget, deletion: bool) {
    if let Some(label) = widget.downcast_ref::<Label>() {
        let pixels = if label.has_css_class("modal-header-title") && !deletion {
            29
        } else if label.has_css_class("modal-field-label")
            || label.has_css_class("settings-subtitle")
        {
            17
        } else {
            20
        };
        line_height(label, pixels);
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        style_text(&widget, deletion);
        child = widget.next_sibling();
    }
}

pub fn field_error(entry: &gtk4::Entry, field: &Box) -> Label {
    let error = error_label();
    error.set_margin_top(4);
    field.append(&error);
    let weak_field = field.downgrade();
    let weak_error = error.downgrade();
    entry.connect_changed(move |_| {
        if let Some(error) = weak_error.upgrade() {
            error.set_visible(false);
        }
        if let Some(field) = weak_field.upgrade() {
            field.remove_css_class("error");
        }
    });
    error
}

pub fn show_field_error(field: &Box, error: &Label, message: &str) {
    field.add_css_class("error");
    show_error(error, &format!("ⓘ {message}"));
}

pub fn error_label() -> Label {
    let label = Label::new(None);
    label.add_css_class("form-error");
    label.set_wrap(true);
    label.set_max_width_chars(40);
    label.set_xalign(0.);
    label.set_visible(false);
    label
}

pub fn bind_field(entry: &gtk4::Entry, field: &Box) {
    if entry.text().is_empty() {
        field.add_css_class("empty-field");
    }
    let weak = field.downgrade();
    entry.connect_changed(move |entry| {
        if let Some(field) = weak.upgrade() {
            if entry.text().is_empty() {
                field.add_css_class("empty-field");
            } else {
                field.remove_css_class("empty-field");
            }
        }
    });
}

pub fn show_error(label: &Label, message: &str) {
    label.set_text(message);
    label.set_visible(true);
}

pub fn inline_row(label: &str, control: &impl IsA<gtk4::Widget>) -> Box {
    labeled_row(label, None, control)
}

fn labeled_row(label: &str, subtitle: Option<&Label>, control: &impl IsA<gtk4::Widget>) -> Box {
    let row = Box::new(Orientation::Horizontal, 12);
    row.add_css_class("proton-inline-row");
    let title = Label::new(Some(label));
    title.add_css_class("inline-field-label");
    title.set_halign(Align::Start);
    title.set_hexpand(true);
    title.set_valign(Align::Center);
    control.set_halign(Align::End);
    control.set_valign(Align::Center);
    if let Some(subtitle) = subtitle {
        let labels = Box::new(Orientation::Vertical, 0);
        labels.set_hexpand(true);
        labels.set_valign(Align::Center);
        labels.append(&title);
        subtitle.set_halign(Align::Start);
        subtitle.set_wrap(true);
        subtitle.set_max_width_chars(40);
        subtitle.add_css_class("settings-subtitle");
        labels.append(subtitle);
        row.append(&labels);
    } else {
        row.append(&title);
    }
    row.append(control);
    row
}

pub fn section(title: &str) -> (Box, Box) {
    let section = Box::new(Orientation::Vertical, 8);
    let label = Label::new(Some(title));
    label.set_halign(Align::Start);
    label.add_css_class("settings-section-title");
    let rows = Box::new(Orientation::Vertical, 16);
    section.append(&label);
    section.append(&rows);
    (section, rows)
}

pub fn row_with_subtitle(label: &str, subtitle: &Label, control: &impl IsA<gtk4::Widget>) -> Box {
    labeled_row(label, Some(subtitle), control)
}

pub fn select(values: &[&str], selected: u32, width: i32) -> DropDown {
    let dropdown = DropDown::new(Some(StringList::new(values)), gtk4::Expression::NONE);
    dropdown.add_css_class("compact-select");
    dropdown.set_selected(selected);
    dropdown.set_size_request(width, -1);
    dropdown.set_cursor_from_name(Some("pointer"));
    dropdown
}

pub struct Segmented {
    pub container: Box,
    pub selected: Rc<Cell<u32>>,
    pub buttons: Vec<ToggleButton>,
}

pub fn segmented(values: &[&str], selected: u32) -> Segmented {
    let container = Box::new(Orientation::Horizontal, 0);
    container.add_css_class("choice-group");
    let selection = Rc::new(Cell::new(selected));
    let mut buttons = Vec::new();
    for (index, value) in values.iter().enumerate() {
        let button = ToggleButton::with_label(value);
        button.set_cursor_from_name(Some("pointer"));
        if let Some(first) = buttons.first() {
            button.set_group(Some(first));
        }
        button.set_active(index as u32 == selected);
        let selection = selection.clone();
        button.connect_toggled(move |button| {
            if button.is_active() {
                selection.set(index as u32);
            }
        });
        container.append(&button);
        buttons.push(button);
    }
    Segmented {
        container,
        selected: selection,
        buttons,
    }
}

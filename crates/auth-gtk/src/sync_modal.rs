use gtk4::{Box, Button, Image, Label, Orientation, prelude::*};
use libadwaita::prelude::*;
use std::rc::Rc;

pub struct ProtonSyncModal;

impl ProtonSyncModal {
    pub fn show<W: IsA<gtk4::Widget>>(
        parent: &W,
        sync: Rc<crate::sync_controller::SyncController>,
    ) -> libadwaita::Dialog {
        let (dialog, content) = crate::controls::modal("", 480);
        dialog.add_css_class("sync-dialog");
        content.set_spacing(12);
        content.set_margin_top(56);
        content.set_margin_bottom(70);

        let image = Image::from_resource(if libadwaita::StyleManager::default().is_dark() {
            "/io/github/x0arch/AuthGtk/proton-sync-dark.png"
        } else {
            "/io/github/x0arch/AuthGtk/proton-sync-light.png"
        });
        image.set_pixel_size(238);
        content.append(&image);

        let text = Box::new(Orientation::Vertical, 4);
        text.set_margin_top(16);
        text.set_margin_bottom(16);
        let title = Label::new(Some("Device sync"));
        title.add_css_class("modal-header-title");
        text.append(&title);

        let description = Label::new(Some(
            "A Proton account is required to enable end-to-end encrypted sync between devices.",
        ));
        description.set_wrap(true);
        description.set_justify(gtk4::Justification::Center);
        description.add_css_class("sync-description");
        description.set_margin_bottom(8);
        text.append(&description);
        content.append(&text);

        for (text, signup, style) in [
            ("Create a free account", true, "cta-add-button"),
            ("Sign in", false, "proton-outline-btn"),
        ] {
            let button = Button::builder()
                .label(text)
                .hexpand(true)
                .css_classes([style, "sync-action"])
                .build();
            button.set_cursor_from_name(Some("pointer"));
            let sync = sync.clone();
            let weak_dialog = dialog.downgrade();
            button.connect_clicked(move |_| {
                sync.login(signup);
                if let Some(dialog) = weak_dialog.upgrade() {
                    dialog.close();
                }
            });
            content.append(&button);
        }

        crate::controls::present_modal(&dialog, parent);
        dialog
    }
}

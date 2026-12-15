use gtk4::{prelude::*, Align, Box, Button, Picture, Label, Orientation, ScrolledWindow, Stack};

#[derive(Clone)]
pub struct EmptyState {
    pub container: Stack,
    pub create: Button,
    pub import: Button,
    pub error: Label,
    title: Label,
    details: Box,
    image: gtk4::Fixed,
}

impl EmptyState {
    pub fn new(codes: &ScrolledWindow) -> Self {
        let container = Stack::new();
        container.add_named(codes, Some("codes"));
        let content = Box::new(Orientation::Vertical, 4);
        content.set_halign(Align::Center);
        content.set_valign(Align::Center);
        content.set_margin_start(24);
        content.set_margin_end(24);
        content.set_margin_bottom(24);

        let picture = Picture::for_resource("/io/github/x0arch/AuthGtk/empty-placeholder.svg");
        picture.set_can_shrink(false);
        let image = gtk4::Fixed::new();
        image.put(&picture, 0., 0.);
        image.add_css_class("empty-placeholder");
        image.set_size_request(240, 136);
        image.set_halign(Align::Center);
        image.set_margin_bottom(8);
        content.append(&image);
        let title = Label::new(Some("No codes yet"));
        title.add_css_class("empty-state-title");
        content.append(&title);

        let details = Box::new(Orientation::Vertical, 12);
        let description = Label::new(Some("Protect your accounts with an extra layer of security."));
        description.add_css_class("sync-description");
        description.set_wrap(true);
        description.set_justify(gtk4::Justification::Center);
        description.set_max_width_chars(48);
        description.set_margin_bottom(8);
        details.append(&description);
        let create = Button::builder().label("Create new code").css_classes(["cta-add-button", "empty-state-action"]).build();
        let import = Button::builder().label("Import codes").css_classes(["proton-outline-btn", "empty-state-action"]).build();
        for button in [&create, &import] {
            button.set_cursor_from_name(Some("pointer"));
            details.append(button);
        }
        let error = crate::controls::error_label();
        details.append(&error);
        content.append(&details);
        container.add_named(&content, Some("empty"));
        Self {container, create, import, error, title, details, image}
    }

    pub fn update(&self, total: usize, has_matches: bool) {
        let empty = total == 0;
        self.container.set_visible_child_name(if has_matches {"codes"} else {"empty"});
        self.image.set_visible(empty);
        self.details.set_visible(empty);
        self.title.set_css_classes(&[if empty { "empty-state-title" } else { "empty-search-title" }]);
        self.title.set_text(if empty {"No codes yet"} else {"No entries matching your search"});
    }
}

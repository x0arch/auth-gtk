use gtk4::{Align, Box, Button, Entry, Image, Label, Orientation, prelude::*};

pub fn build() -> (Box, Button, Entry) {
    let navbar = Box::new(Orientation::Horizontal, 10);
    navbar.add_css_class("proton-navbar");
    let content = Box::new(Orientation::Horizontal, 8);
    let plus = Image::from_resource("/io/github/x0arch/AuthGtk/plus.svg");
    plus.set_pixel_size(16);
    content.append(&plus);
    content.append(&Label::new(Some("Add")));
    let add = Button::builder()
        .child(&content)
        .css_classes(["cta-add-button", "navbar-add-button"])
        .valign(Align::Center)
        .build();
    navbar.append(&add);
    add.set_cursor_from_name(Some("pointer"));
    let search = Entry::new();
    search.add_css_class("proton-search-input");
    search.add_css_class("empty-search");
    search.set_icon_from_paintable(
        gtk4::EntryIconPosition::Primary,
        Some(&gtk4::gdk::Texture::from_resource(
            "/io/github/x0arch/AuthGtk/magnifier.svg",
        )),
    );
    search.set_icon_activatable(gtk4::EntryIconPosition::Primary, false);
    search.set_placeholder_text(Some("Search"));
    search.set_hexpand(true);
    search.set_valign(Align::Center);
    let clear = gtk4::gdk::Texture::from_resource("/io/github/x0arch/AuthGtk/close.svg");
    search.connect_changed(move |entry| {
        entry.set_icon_from_paintable(
            gtk4::EntryIconPosition::Secondary,
            (!entry.text().is_empty()).then_some(&clear),
        );
        if entry.text().is_empty() {
            entry.add_css_class("empty-search");
        } else {
            entry.remove_css_class("empty-search");
        }
    });
    search.connect_icon_release(|entry, position| {
        if position == gtk4::EntryIconPosition::Secondary {
            entry.set_text("");
            entry.grab_focus();
        }
    });
    navbar.append(&search);
    let cog = Image::from_resource("/io/github/x0arch/AuthGtk/cog.svg");
    cog.set_pixel_size(20);
    let settings = Button::builder()
            .child(&cog)
            .css_classes(["proton-gear-button"])
            .valign(Align::Center)
            .tooltip_text("Settings")
            .action_name("win.settings")
            .build();
    settings.set_cursor_from_name(Some("pointer"));
    navbar.append(&settings);
    (navbar, add, search)
}

pub fn install_type_to_search(window: &libadwaita::ApplicationWindow, search: &Entry) {
    use libadwaita::prelude::*;
    let keys = gtk4::EventControllerKey::new();
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let weak = window.downgrade();
    let search = search.clone();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        let Some(window) = weak.upgrade() else { return gtk4::glib::Propagation::Proceed; };
        let editing_search = gtk4::prelude::GtkWindowExt::focus(&window).is_some_and(|focus| focus == search.clone().upcast::<gtk4::Widget>() || focus.is_ancestor(&search));
        if window.visible_dialog().is_some() || !search.is_mapped() || editing_search {
            return gtk4::glib::Propagation::Proceed;
        }
        if modifiers.intersects(gtk4::gdk::ModifierType::CONTROL_MASK | gtk4::gdk::ModifierType::ALT_MASK | gtk4::gdk::ModifierType::SUPER_MASK) {
            return gtk4::glib::Propagation::Proceed;
        }
        if let Some(character) = key.to_unicode().filter(|character| !character.is_control()) {
            search.grab_focus();
            let mut position = search.position();
            search.insert_text(&character.to_string(), &mut position);
            search.set_position(position);
            return gtk4::glib::Propagation::Stop;
        }
        gtk4::glib::Propagation::Proceed
    });
    window.add_controller(keys);
}

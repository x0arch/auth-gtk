use crate::animated_card::AnimatedCard;
use crate::animated_code::AnimatedCode;
use crate::rounded_icon::RoundedIcon;
use crate::timer_ring::TimerRing;
use auth_core::models::AuthenticatorItem;
use gtk4::gdk_pixbuf::Pixbuf;
use gtk4::prelude::*;
use gtk4::{Align, Box, Label, Orientation, Picture};
use libadwaita::prelude::BinExt;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone)]
pub struct ItemRow {
    pub container: AnimatedCard,
    pub item: Rc<RefCell<AuthenticatorItem>>,
    issuer_label: Label,
    account_label: Label,
    icon: RoundedIcon,
    sync_spinner: gtk4::Spinner,
    code_label: AnimatedCode,
    pub(crate) next_box: Box,
    next_code_label: Label,
    timer_ring: TimerRing,
    pub(crate) raw_code: Rc<RefCell<String>>,
    pub(crate) raw_next_code: Rc<RefCell<String>>,
    hide_codes: Rc<Cell<bool>>,
    animate_codes: Rc<Cell<bool>>,
    boxed_codes: Rc<Cell<bool>>,
    clock: Rc<RefCell<auth_core::codes::CodeClock>>,
}

impl ItemRow {
    pub fn new(item: AuthenticatorItem) -> Self {
        let item_rc = Rc::new(RefCell::new(item));
        let raw_code = Rc::new(RefCell::new(String::new()));

        // Main card container
        let content = Box::new(Orientation::Vertical, 0);
        content.add_css_class("proton-item-card");
        let container = AnimatedCard::new(&content);
        container.set_hexpand(true);
        {
            let item = item_rc.borrow();
            container.set_search_terms(&item.payload.issuer, &item.payload.name);
        }

        let issuer_str = if !item_rc.borrow().payload.issuer.is_empty() {
            item_rc.borrow().payload.issuer.clone()
        } else {
            item_rc.borrow().payload.name.clone()
        };

        let account_str = if !item_rc.borrow().payload.issuer.is_empty() {
            item_rc.borrow().payload.name.clone()
        } else {
            String::new()
        };

        // Top row: service icon + title/account + countdown ring
        let top_row = Box::new(Orientation::Horizontal, 8);
        top_row.set_valign(Align::Center);

        // Fixed 36x36px square logo container
        let logo_container = RoundedIcon::new();
        logo_container.add_css_class("item-logo-box");
        logo_container.set_size_request(36, 36);
        logo_container.set_hexpand(false);
        logo_container.set_valign(Align::Center);
        logo_container.set_halign(Align::Start);

        // Look up a local service icon scaled to 36x36px
        set_brand_icon(&logo_container, &item_rc.borrow().payload.issuer);
        let logo_overlay = gtk4::Overlay::new();
        logo_overlay.set_child(Some(&logo_container));
        let sync_spinner = gtk4::Spinner::builder()
            .halign(Align::End)
            .valign(Align::Start)
            .css_classes(["osd", "circular"])
            .can_target(false)
            .visible(false)
            .build();
        sync_spinner.update_property(&[gtk4::accessible::Property::Label("Waiting to sync")]);
        logo_overlay.add_overlay(&sync_spinner);
        top_row.append(&logo_overlay);

        // Text column: service title + account label
        let title_box = Box::new(Orientation::Vertical, 1);
        title_box.set_valign(Align::Center);
        title_box.set_hexpand(true);

        let issuer_lbl = Label::new(Some(&issuer_str));
        issuer_lbl.add_css_class("item-issuer-title");
        issuer_lbl.set_halign(Align::Fill);
        issuer_lbl.set_xalign(0.);
        issuer_lbl.set_single_line_mode(true);
        issuer_lbl.set_max_width_chars(20);
        issuer_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title_box.append(&issuer_lbl);

        let account_lbl = Label::new(Some(&account_str));
        account_lbl.add_css_class("item-account-subtitle");
        account_lbl.set_halign(Align::Fill);
        account_lbl.set_xalign(0.);
        account_lbl.set_single_line_mode(true);
        account_lbl.set_max_width_chars(25);
        account_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        if account_str.is_empty() {
            account_lbl.set_visible(false);
        }
        title_box.append(&account_lbl);
        top_row.append(&title_box);
        container.set_search_labels(&issuer_lbl, &account_lbl);

        // Circular countdown ring (TimerRing)
        let timer_ring = TimerRing::new();
        timer_ring.set_valign(Align::Center);
        timer_ring.set_halign(Align::End);
        top_row.append(&timer_ring);

        content.append(&top_row);

        // Subtle horizontal divider (.item-divider)
        let divider = Box::new(Orientation::Horizontal, 0);
        divider.add_css_class("item-divider");
        content.append(&divider);

        // Bottom row: current code on the left + Next preview on the right
        let bottom_row = Box::new(Orientation::Horizontal, 8);
        bottom_row.set_valign(Align::Center);

        let code_label = AnimatedCode::new();
        code_label.add_css_class("item-current-code");
        code_label.set_halign(Align::Start);
        code_label.set_valign(Align::Center);
        code_label.set_hexpand(true);
        bottom_row.append(&code_label);

        let next_box = Box::new(Orientation::Vertical, 0);
        next_box.set_halign(Align::End);
        next_box.set_valign(Align::Center);

        let next_title = Label::new(Some("Next"));
        next_title.add_css_class("item-next-title");
        next_title.set_halign(Align::Start);
        let line_height = gtk4::pango::AttrList::new();
        line_height.insert(gtk4::pango::AttrFloat::new_line_height(20.0 / 14.0));
        next_title.set_attributes(Some(&line_height));
        next_box.append(&next_title);

        let next_code_label = Label::new(Some("--- ---"));
        next_code_label.add_css_class("item-next-code");
        next_code_label.set_halign(Align::Start);
        next_code_label.set_attributes(Some(&line_height));
        next_box.append(&next_code_label);

        bottom_row.append(&next_box);
        content.append(&bottom_row);

        Self {
            container,
            item: item_rc,
            issuer_label: issuer_lbl,
            account_label: account_lbl,
            icon: logo_container,
            sync_spinner,
            code_label,
            next_box,
            next_code_label,
            timer_ring,
            raw_code,
            raw_next_code: Rc::new(RefCell::new(String::new())),
            hide_codes: Rc::new(Cell::new(false)),
            animate_codes: Rc::new(Cell::new(true)),
            boxed_codes: Rc::new(Cell::new(false)),
            clock: Rc::new(RefCell::new(auth_core::codes::CodeClock::default())),
        }
    }

    pub fn refresh_at(&self, now: Duration) -> bool {
        let mut clock = self.clock.borrow_mut();
        let result = clock.refresh(&self.item.borrow().payload.uri, now.as_secs());
        let valid = result.is_ok();
        if !matches!(result, Ok(false)) {
            self.update_code(clock.current(), clock.next());
        }
        drop(clock);
        self.update_timer_duration(now);
        valid
    }

    pub fn update_sync_indicator(&self, enabled: bool) {
        let pending = enabled && self.item.borrow().sync_metadata.is_none();
        self.sync_spinner.set_visible(pending);
        self.sync_spinner.set_spinning(pending);
    }

    pub fn refresh_labels(&self) {
        let item = self.item.borrow();
        self.container
            .set_search_terms(&item.payload.issuer, &item.payload.name);
        self.issuer_label
            .set_text(if item.payload.issuer.is_empty() {
                &item.payload.name
            } else {
                &item.payload.issuer
            });
        self.account_label.set_text(&item.payload.name);
        self.account_label
            .set_visible(!item.payload.issuer.is_empty());
        set_brand_icon(&self.icon, &item.payload.issuer);
    }

    pub fn update_timer_duration(&self, now: Duration) {
        let period = self.effective_period();
        let (fraction, seconds_int) = countdown_progress_duration(now, period);

        self.update_progress(fraction, seconds_int);
    }

    fn effective_period(&self) -> u32 {
        self.clock
            .borrow()
            .period()
            .map(u32::from)
            .unwrap_or(self.item.borrow().payload.period)
            .max(1)
    }

    pub fn update_code(&self, current: &str, next: &str) {
        let changed = *self.raw_code.borrow() != current;
        *self.raw_code.borrow_mut() = current.to_string();
        *self.raw_next_code.borrow_mut() = next.to_string();
        self.render_code(changed && self.animate_codes.get() && !self.hide_codes.get());
    }

    pub fn scrub(&self) {
        use zeroize::Zeroize;
        self.raw_code.borrow_mut().zeroize();
        self.raw_next_code.borrow_mut().zeroize();
        {
            let mut item = self.item.borrow_mut();
            item.payload.secret.zeroize();
            item.payload.uri.zeroize();
            item.payload.note.zeroize();
            item.payload.name.zeroize();
            item.payload.issuer.zeroize();
        }
        self.issuer_label.set_text("");
        self.account_label.set_text("");
        self.next_code_label.set_text("");
    }

    fn render_code(&self, animate: bool) {
        let current = self.raw_code.borrow();
        let next = self.raw_next_code.borrow();
        let display = |code: &str| {
            if self.hide_codes.get() {
                "·".repeat(code.chars().count())
            } else {
                code.into()
            }
        };
        let fmt_current = if self.boxed_codes.get() {
            display(&current)
        } else {
            format_otp_code(&display(&current))
        };
        let fmt_next = format_otp_code(&display(&next));
        self.code_label
            .set_code(&fmt_current, animate, self.boxed_codes.get());
        if self.next_code_label.text() != fmt_next {
            self.next_code_label.set_text(&fmt_next);
        }
    }

    pub fn set_appearance(&self, hide: bool, animate: bool, boxed: bool) {
        let changed = self.hide_codes.get() != hide
            || self.animate_codes.get() != animate
            || self.boxed_codes.get() != boxed;
        self.hide_codes.set(hide);
        self.animate_codes.set(animate);
        self.boxed_codes.set(boxed);
        if changed {
            self.render_code(false);
        }
    }

    pub fn update_progress(&self, fraction: f64, seconds_remaining: u32) {
        self.timer_ring
            .set_progress(fraction, seconds_remaining, seconds_remaining <= 5);
    }

    pub fn matches_normalized_query(&self, query: &str) -> bool {
        self.container.matches_normalized_query(query)
    }
}

fn format_otp_code(code: &str) -> String {
    let clean = code.trim();
    let chars: Vec<_> = clean.chars().collect();
    let group = if chars.len() > 4 && chars.len() % 4 == 0 {
        4
    } else if chars.len() % 3 == 0 {
        3
    } else {
        chars.len().max(1)
    };
    chars
        .chunks(group)
        .map(|chunk| chunk.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
}

fn brand_texture(path: &str) -> Option<gtk4::gdk::Texture> {
    thread_local! {
        static LOGOS: RefCell<std::collections::HashMap<String, gtk4::gdk::Texture>> =
            RefCell::default();
    }
    LOGOS.with(|logos| {
        let mut logos = logos.borrow_mut();
        if let Some(texture) = logos.get(path) {
            return Some(texture.clone());
        }
        let pixbuf = Pixbuf::from_resource_at_scale(path, 36, 36, false).ok()?;
        let texture = gtk4::gdk::Texture::for_pixbuf(&pixbuf);
        logos.insert(path.to_owned(), texture.clone());
        Some(texture)
    })
}

fn set_brand_icon(icon: &RoundedIcon, issuer: &str) {
    icon.remove_css_class("item-logo-fallback");
    if let Some(path) = resolve_brand_icon(issuer) {
        if let Some(texture) = brand_texture(&path) {
            let picture = Picture::for_paintable(&texture);
            picture.set_size_request(36, 36);
            picture.set_can_shrink(true);
            picture.add_css_class("item-logo-image");
            icon.set_child(Some(&picture));
            return;
        }
    }
    let initial = issuer
        .trim()
        .chars()
        .find(|c| c.is_alphanumeric())
        .unwrap_or('–')
        .to_uppercase()
        .to_string();
    let label = Label::new(Some(&initial));
    icon.add_css_class("item-logo-fallback");
    label.add_css_class("item-logo-text");
    label.set_halign(Align::Center);
    label.set_valign(Align::Center);
    icon.set_child(Some(&label));
}

fn resolve_brand_icon(issuer: &str) -> Option<String> {
    use gtk4::{gio, glib};
    use proton_authenticator::TOTPIssuerMapper;
    use std::sync::{LazyLock, Once};

    static ISSUERS: LazyLock<TOTPIssuerMapper> = LazyLock::new(TOTPIssuerMapper::new);
    static CATALOG: Once = Once::new();
    CATALOG.call_once(|| {
        let bytes = glib::Bytes::from_static(include_bytes!("../resources/services.gresource"));
        gio::resources_register(&gio::Resource::from_data(&bytes).expect("service logos"));
    });

    let issuer = issuer.trim().to_ascii_lowercase();
    let key = match issuer.as_str() {
        "chatgpt" => "openai",
        "inst" => "instagram",
        "leomail" => "microsoft",
        "nvidia" => return Some("/io/github/x0arch/AuthGtk/icons/nvidia.png".into()),
        other => other,
    };
    let domain = ISSUERS.lookup(key)?.domain;
    if domain == "github.com" {
        return Some("/io/github/x0arch/AuthGtk/services/github.com.png".into());
    }
    // Prefer the existing high-resolution artwork where available.
    let local = match domain.as_str() {
        "openai.com" => "chatgpt",
        "instagram.com" => "inst",
        "proton.me" => "proton",
        _ => key,
    };
    let path = format!("/io/github/x0arch/AuthGtk/icons/{local}.png");
    if gio::resources_get_info(&path, gio::ResourceLookupFlags::NONE).is_ok() {
        return Some(path);
    }
    let path = format!("/io/github/x0arch/AuthGtk/services/{domain}.png");
    gio::resources_get_info(&path, gio::ResourceLookupFlags::NONE).ok().map(|_| path)
}

fn countdown_progress_duration(now: Duration, period: u32) -> (f64, u32) {
    let period_u32 = period.max(1);
    let period_u64 = u64::from(period_u32);
    let elapsed_secs = (now.as_secs() % period_u64) as u32;
    let elapsed_f64 = f64::from(elapsed_secs) + f64::from(now.subsec_nanos()) * 1e-9;
    let period_f64 = f64::from(period_u32);
    let remaining = (period_f64 - elapsed_f64).clamp(0.0, period_f64);
    let fraction = (remaining / period_f64).clamp(0.0, 1.0);
    let seconds_int = (period_u32 - elapsed_secs).clamp(1, period_u32);
    (fraction, seconds_int)
}

#[cfg(test)]
fn countdown_progress(now_f64: f64, period: u32) -> (f64, u32) {
    let period_u32 = period.max(1);
    let period_f64 = period_u32 as f64;
    let elapsed = now_f64.rem_euclid(period_f64);
    let remaining = period_f64 - elapsed;
    let fraction = (remaining / period_f64).clamp(0.0, 1.0);
    let seconds_int = (remaining.ceil() as u32).clamp(1, period_u32);
    (fraction, seconds_int)
}

#[cfg(test)]
mod tests {
    use super::{countdown_progress, countdown_progress_duration, resolve_brand_icon};

    #[test]
    fn icons_match_only_complete_issuers() {
        gtk4::gio::resources_register_include!("auth.gresource").unwrap();
        assert!(resolve_brand_icon(" ChatGPT ").unwrap().ends_with("/chatgpt.png"));
        assert_eq!(resolve_brand_icon("OPENAI"), resolve_brand_icon("ChatGPT"));
        assert!(resolve_brand_icon("Google").unwrap().ends_with("/google.png"));
        assert_eq!(resolve_brand_icon("example@googlemail.com"), None);
        assert_eq!(resolve_brand_icon("Instant"), None);
        assert_eq!(resolve_brand_icon(""), None);
    }

    #[test]
    fn bundled_service_icons_load() {
        gtk4::gio::resources_register_include!("auth.gresource").unwrap();
        for issuer in [
            "ChatGPT",
            "Roblox",
            "Google",
            "VK",
            "Instagram",
            "Bybit",
            "GitHub",
            "TikTok",
            "ProtonMail",
            "OKX",
            "Microsoft",
            "Discord",
            "NVIDIA",
            "Dropbox",
            "Amazon Web Services",
        ] {
            let path = resolve_brand_icon(issuer).unwrap_or_else(|| panic!("{issuer}"));
            super::Pixbuf::from_resource_at_scale(&path, 36, 36, false).unwrap();
        }
    }
    use auth_core::codes::CodeClock;
    use std::time::Duration;

    #[test]
    fn countdown_never_shows_zero_before_rollover() {
        assert_eq!(countdown_progress(0.0, 30).1, 30);
        assert_eq!(countdown_progress(0.01, 30).1, 30);
        assert_eq!(countdown_progress(1.0, 30).1, 29);
        assert_eq!(countdown_progress(29.01, 30).1, 1);
        assert_eq!(countdown_progress(29.51, 30).1, 1);
        assert_eq!(countdown_progress(29.999, 30).1, 1);
        assert_eq!(countdown_progress(30.0, 30).1, 30);
    }

    #[test]
    fn countdown_handles_custom_and_zero_periods() {
        assert_eq!(countdown_progress(59.9, 60).1, 1);
        assert_eq!(countdown_progress(60.0, 60).1, 60);
        let (fraction, seconds) = countdown_progress(12.34, 0);
        assert!(fraction.is_finite() && (0.0..=1.0).contains(&fraction));
        assert_eq!(seconds, 1);
    }

    #[test]
    fn duration_countdown_matches_code_clock_at_modern_timestamps_and_custom_periods() {
        for period in [30_u32, 45, 60] {
            let uri = format!(
                "otpauth://totp/Test?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&algorithm=SHA1&digits=6&period={period}"
            );
            let base = 1_797_075_000_u64;
            let boundary = base - (base % u64::from(period)) + u64::from(period);
            let before = Duration::new(boundary - 1, 999_999_999);
            let exact = Duration::new(boundary, 0);

            let mut clock = CodeClock::default();
            assert!(clock.refresh(&uri, before.as_secs()).unwrap());
            let prev_code = clock.current().to_owned();
            let expected_next = clock.next().to_owned();
            let (frac_before, secs_before) = countdown_progress_duration(before, period);
            assert_eq!(secs_before, 1);
            assert!(frac_before > 0.0 && frac_before < 1e-6);
            assert!(!clock.refresh(&uri, before.as_secs()).unwrap());

            assert!(clock.refresh(&uri, exact.as_secs()).unwrap());
            assert_eq!(clock.current(), expected_next);
            assert_ne!(clock.current(), prev_code);
            let (frac_exact, secs_exact) = countdown_progress_duration(exact, period);
            assert_eq!(secs_exact, period);
            assert!((frac_exact - 1.0).abs() < f64::EPSILON);
        }

        let (fraction, seconds) =
            countdown_progress_duration(Duration::new(1_797_075_389, 500_000_000), 0);
        assert!(fraction.is_finite() && (0.0..=1.0).contains(&fraction));
        assert_eq!(seconds, 1);
    }
}

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use std::cell::Cell;

#[derive(Default)]
pub(crate) struct TimerRingState {
    pub fraction: Cell<f64>,
    pub quantized: Cell<u16>,
    pub seconds_left: Cell<u32>,
    pub is_expiring: Cell<bool>,
}

impl TimerRingState {
    /// Update ring state atomically without short-circuiting so `seconds_left`
    /// and `is_expiring` never lag behind when `quantized` changes every tick.
    pub fn set(&self, fraction: f64, seconds_left: u32, is_expiring: bool) -> bool {
        let clamped = fraction.clamp(0.0, 1.0);
        let quantized = (clamped * 120.0).round() as u16;
        let q_changed = self.quantized.replace(quantized) != quantized;
        let s_changed = self.seconds_left.replace(seconds_left) != seconds_left;
        let e_changed = self.is_expiring.replace(is_expiring) != is_expiring;
        self.fraction.set(clamped);
        q_changed || s_changed || e_changed
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct TimerRing {
        pub(crate) state: TimerRingState,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TimerRing {
        const NAME: &'static str = "TimerRing";
        type Type = super::TimerRing;
        type ParentType = gtk4::Widget;
    }

    impl ObjectImpl for TimerRing {}

    impl WidgetImpl for TimerRing {
        fn measure(&self, _orientation: gtk4::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            (36, 36, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let width = self.obj().width() as f32;
            let height = self.obj().height() as f32;
            if width <= 0.0 || height <= 0.0 {
                return;
            }

            let size = width.min(height);
            let center_x = width / 2.0;
            let center_y = height / 2.0;
            let radius = (size / 2.0) - 3.0;

            let fraction = self.state.fraction.get().clamp(0.0, 1.0);
            let secs = self.state.seconds_left.get();
            let dark = libadwaita::StyleManager::default().is_dark();
            // Cards on the same countdown share one Cairo recording.
            type RingKey = (f32, f32, f64, u32, bool);
            thread_local! {
                static LAST: std::cell::RefCell<Option<(RingKey, gtk4::gsk::RenderNode)>> =
                    const { std::cell::RefCell::new(None) };
            }
            let key = (width, height, fraction, secs, dark);
            if let Some(node) = LAST.with_borrow(|last| {
                last.as_ref().filter(|(k, _)| *k == key).map(|(_, node)| node.clone())
            }) {
                snapshot.append_node(node);
                return;
            }
            let ring = gtk4::Snapshot::new();
            let cr = ring.append_cairo(&gtk4::graphene::Rect::new(0.0, 0.0, width, height));

            // Matches OTPDonut.tsx arc geometry:
            // startAngle = -PI / 2 (12 o'clock)
            // endAngle = startAngle + (1.0 - fraction) * 2 * PI
            let start_angle = -std::f64::consts::FRAC_PI_2;
            let end_angle = start_angle + (1.0 - fraction) * (2.0 * std::f64::consts::PI);

            let set_color = |night: [u8; 3], day: [u8; 3]| {
                let [r, g, b] = if dark { night } else { day };
                cr.set_source_rgb(r as f64 / 255., g as f64 / 255., b as f64 / 255.);
            };

            // 1. Background (empty) ring track from start_angle to end_angle
            cr.set_line_width(3.0);
            set_color([48, 45, 69], [236, 229, 255]);
            let _ = cr.arc(
                center_x as f64,
                center_y as f64,
                radius as f64,
                start_angle,
                end_angle,
            );
            let _ = cr.stroke();

            // 2. Active filled arc from end_angle to start_angle (decreases clockwise)
            if fraction > 0.0 {
                if secs <= 5 {
                    // Danger (red)
                    set_color([240, 143, 164], [204, 45, 79]);
                } else if secs <= 10 {
                    // Warning (amber)
                    set_color([255, 184, 77], [230, 82, 0]);
                } else {
                    // --primary from the original Authenticator themes.
                    set_color([167, 121, 255], [138, 110, 255]);
                }

                let _ = cr.arc(
                    center_x as f64,
                    center_y as f64,
                    radius as f64,
                    end_angle,
                    start_angle + 2.0 * std::f64::consts::PI,
                );
                let _ = cr.stroke();
            }

            // 3. Remaining seconds label centered inside the ring
            let text = format!("{}", secs);
            cr.select_font_face("Inter", gtk4::cairo::FontSlant::Normal, gtk4::cairo::FontWeight::Normal);
            cr.set_font_size(12.0);

            set_color([223, 223, 223], [82, 82, 122]);

            if let Ok(extents) = cr.text_extents(&text) {
                let x = center_x as f64 - (extents.width() / 2.0 + extents.x_bearing());
                let y = center_y as f64 - (extents.height() / 2.0 + extents.y_bearing());
                cr.move_to(x, y);
                let _ = cr.show_text(&text);
            }
            drop(cr);
            if let Some(node) = ring.to_node() {
                snapshot.append_node(&node);
                LAST.set(Some((key, node)));
            }
        }
    }
}

glib::wrapper! {
    pub struct TimerRing(ObjectSubclass<imp::TimerRing>)
        @extends gtk4::Widget;
}

impl Default for TimerRing {
    fn default() -> Self {
        Self::new()
    }
}

impl TimerRing {
    pub fn new() -> Self {
        glib::Object::builder().build()
    }

    pub fn set_progress(&self, fraction: f64, seconds_left: u32, is_expiring: bool) {
        if self.imp().state.set(fraction, seconds_left, is_expiring) {
            self.queue_draw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TimerRingState;

    fn expected_countdown(now_ms: u64, period_secs: u64) -> (f64, u32, bool) {
        let period_ms = period_secs * 1000;
        let elapsed_ms = now_ms % period_ms;
        let remaining_ms = period_ms - elapsed_ms;
        let fraction = (remaining_ms as f64 / period_ms as f64).clamp(0.0, 1.0);
        let seconds_left = (period_secs - (elapsed_ms / 1000)) as u32;
        (fraction, seconds_left, seconds_left <= 5)
    }

    #[test]
    fn initial_unlock_update_sets_seconds_immediately_even_when_quantized_changes() {
        let state = TimerRingState::default();
        assert_eq!(state.seconds_left.get(), 0);
        assert!(state.set(0.84, 25, false));
        assert_eq!(state.seconds_left.get(), 25);
        assert!(!state.is_expiring.get());
    }

    #[test]
    fn period_rollover_clears_one_second_and_expiring_state_immediately() {
        let state = TimerRingState::default();
        assert!(state.set(0.03, 1, true));
        assert_eq!(state.seconds_left.get(), 1);
        assert!(state.is_expiring.get());

        // Across rollover quantized jumps from ~4 to ~119; seconds_left must reset to 30 immediately.
        assert!(state.set(0.995, 30, false));
        assert_eq!(state.seconds_left.get(), 30);
        assert!(!state.is_expiring.get());
    }

    #[test]
    fn ticks_every_200ms_never_stall_on_one_across_rollover_for_various_periods() {
        for period in [30_u64, 45, 60] {
            let state = TimerRingState::default();
            let start_ms = (period - 4) * 1000;
            let end_ms = (period + 3) * 1000;
            for now_ms in (start_ms..=end_ms).step_by(200) {
                let (fraction, expected_secs, expected_exp) = expected_countdown(now_ms, period);
                state.set(fraction, expected_secs, expected_exp);
                assert_eq!(
                    state.seconds_left.get(),
                    expected_secs,
                    "period={period} now_ms={now_ms}"
                );
                assert_eq!(
                    state.is_expiring.get(),
                    expected_exp,
                    "period={period} now_ms={now_ms}"
                );
            }
        }
    }
}

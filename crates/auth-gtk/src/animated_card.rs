use gtk4::{glib, prelude::*, subclass::prelude::*};
use libadwaita::{self as adw, prelude::*, subclass::prelude::*};
use std::cell::{Cell, RefCell};

const DURATION: i64 = 220_000;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct AnimatedCard {
        pub grid: glib::WeakRef<gtk4::FlowBox>,
        pub previous: Cell<Option<(f32, f32)>>,
        pub offset: Cell<(f32, f32)>,
        pub started: Cell<Option<i64>>,
        pub tracking_until: Cell<i64>,
        pub tick: RefCell<Option<gtk4::TickCallbackId>>,
        pub pressed: Cell<bool>,
        pub press_amount: Cell<f64>,
        pub press_animation: RefCell<Option<adw::TimedAnimation>>,
        pub search_terms: RefCell<(String, String)>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for AnimatedCard {
        const NAME: &'static str = "AuthenticatorAnimatedCard";
        type Type = super::AnimatedCard;
        type ParentType = adw::Bin;
    }
    impl ObjectImpl for AnimatedCard {
        fn dispose(&self) {
            if let Some(tick) = self.tick.borrow_mut().take() {
                tick.remove();
            }
            if let Some(animation) = self.press_animation.borrow_mut().take() {
                animation.pause();
            }
        }
    }
    impl BinImpl for AnimatedCard {}
    impl WidgetImpl for AnimatedCard {
        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let obj = self.obj();
            let now = obj
                .frame_clock()
                .map(|clock| clock.frame_time())
                .unwrap_or(0);
            if self.tracking_until.get() > now {
                if let Some(grid) = self.grid.upgrade() {
                    if let Some(point) =
                        obj.compute_point(&grid, &gtk4::graphene::Point::new(0., 0.))
                    {
                        let current = (point.x(), point.y());
                        if let Some(previous) = self.previous.replace(Some(current)) {
                            if (previous.0 - current.0).abs() + (previous.1 - current.1).abs() > 0.5
                            {
                                let offset = obj.offset_at(now);
                                self.offset.set((
                                    previous.0 + offset.0 - current.0,
                                    previous.1 + offset.1 - current.1,
                                ));
                                self.started.set(Some(now));
                                obj.ensure_tick();
                            }
                        }
                    }
                }
            }
            let (x, y) = obj.offset_at(now);
            snapshot.save();
            snapshot.translate(&gtk4::graphene::Point::new(x, y));
            let scale = 1. - self.press_amount.get() as f32 * 0.01;
            let center =
                gtk4::graphene::Point::new(obj.width() as f32 / 2., obj.height() as f32 / 2.);
            snapshot.translate(&center);
            snapshot.scale(scale, scale);
            snapshot.translate(&gtk4::graphene::Point::new(-center.x(), -center.y()));
            self.parent_snapshot(snapshot);
            snapshot.restore();
        }
    }
}

glib::wrapper! {
    pub struct AnimatedCard(ObjectSubclass<imp::AnimatedCard>)
        @extends gtk4::Widget, adw::Bin,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl AnimatedCard {
    pub fn new(child: &gtk4::Box) -> Self {
        let obj: Self = glib::Object::builder().build();
        obj.set_child(Some(child));
        obj.set_overflow(gtk4::Overflow::Visible);
        obj.set_cursor_from_name(Some("pointer"));
        let press = gtk4::GestureClick::new();
        press.set_button(gtk4::gdk::BUTTON_PRIMARY);
        press.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = obj.downgrade();
        press.connect_pressed(move |_, _, x, y| {
            if let Some(card) = weak.upgrade() {
                if card.pick(x, y, gtk4::PickFlags::DEFAULT).is_some_and(|w| {
                    w.is::<gtk4::Button>() || w.ancestor(gtk4::Button::static_type()).is_some()
                }) {
                    return;
                }
                card.set_pressed(true);
            }
        });
        let weak = obj.downgrade();
        press.connect_released(move |_, _, _, _| {
            if let Some(card) = weak.upgrade() {
                card.set_pressed(false);
            }
        });
        let weak = obj.downgrade();
        press.connect_cancel(move |_, _| {
            if let Some(card) = weak.upgrade() {
                card.set_pressed(false);
            }
        });
        let weak = obj.downgrade();
        press.connect_stopped(move |_| {
            if let Some(card) = weak.upgrade() {
                card.set_pressed(false);
            }
        });
        obj.add_controller(press);
        obj
    }

    pub fn set_pressed(&self, pressed: bool) {
        let imp = self.imp();
        if imp.pressed.replace(pressed) == pressed {
            return;
        }
        if let Some(animation) = imp.press_animation.borrow_mut().take() {
            animation.pause();
        }
        let weak = self.downgrade();
        let target = adw::CallbackAnimationTarget::new(move |value| {
            if let Some(card) = weak.upgrade() {
                card.imp().press_amount.set(value);
                card.queue_draw();
            }
        });
        let animation = adw::TimedAnimation::new(
            self,
            imp.press_amount.get(),
            if pressed { 1. } else { 0. },
            if pressed { 90 } else { 140 },
            target,
        );
        animation.set_easing(adw::Easing::EaseOutCubic);
        *imp.press_animation.borrow_mut() = Some(animation.clone());
        animation.play();
    }

    fn offset_at(&self, now: i64) -> (f32, f32) {
        let imp = self.imp();
        let Some(start) = imp.started.get() else {
            return (0., 0.);
        };
        let remaining = 1. - ((now - start) as f32 / DURATION as f32).clamp(0., 1.);
        let scale = remaining.powi(3);
        let (x, y) = imp.offset.get();
        (x * scale, y * scale)
    }

    fn ensure_tick(&self) {
        if self.imp().tick.borrow().is_some() {
            return;
        }
        let tick = self.add_tick_callback(|card, clock| {
            card.queue_draw();
            let imp = card.imp();
            if imp
                .started
                .get()
                .is_none_or(|start| clock.frame_time() - start >= DURATION)
            {
                imp.started.set(None);
                imp.offset.set((0., 0.));
                imp.tick.borrow_mut().take();
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
        *self.imp().tick.borrow_mut() = Some(tick);
    }

    pub fn track_reordering(&self, grid: &gtk4::FlowBox) {
        let imp = self.imp();
        imp.grid.set(Some(grid));
        imp.previous.set(
            self.compute_point(grid, &gtk4::graphene::Point::new(0., 0.))
                .map(|point| (point.x(), point.y())),
        );
        imp.tracking_until.set(i64::MAX);
    }

    pub fn finish_reordering(&self) {
        let now = self
            .frame_clock()
            .map(|clock| clock.frame_time())
            .unwrap_or(0);
        self.imp().tracking_until.set(now + DURATION);
        self.queue_draw();
    }

    pub fn set_search_terms(&self, issuer: &str, name: &str) {
        *self.imp().search_terms.borrow_mut() = (issuer.to_lowercase(), name.to_lowercase());
    }

    pub fn matches_normalized_query(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        let terms = self.imp().search_terms.borrow();
        terms.0.contains(query) || terms.1.contains(query)
    }
}

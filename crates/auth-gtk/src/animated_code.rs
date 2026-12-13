use gtk4::{glib, prelude::*, subclass::prelude::*};
use std::cell::{Cell, RefCell};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct AnimatedCode {
        pub text: RefCell<String>,
        pub started: Cell<Option<i64>>,
        pub tick: RefCell<Option<gtk4::TickCallbackId>>,
        pub boxed: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for AnimatedCode {
        const NAME: &'static str = "AuthenticatorAnimatedCode";
        type Type = super::AnimatedCode;
        type ParentType = gtk4::Box;
    }
    impl ObjectImpl for AnimatedCode {}
    impl BoxImpl for AnimatedCode {}
    impl WidgetImpl for AnimatedCode {
        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let obj = self.obj();
            let elapsed = self.started.get().and_then(|start| obj.frame_clock().map(|clock| (clock.frame_time() - start) as f64 / 1000.));
            let mut child = obj.first_child();
            let mut index = 0;
            while let Some(digit) = child {
                let space = digit.has_css_class("code-space");
                if let Some(elapsed) = elapsed.filter(|_| !space) {
                    // Original useCodeAnimation: alternating ±20px, 500ms ease-out,
                    // staggered by 50ms per digit (restarted for each group).
                    let progress = ((elapsed - 50. - index as f64 * 50.) / 500.).clamp(0., 1.);
                    let eased = 1. - (1. - progress).powi(3);
                    snapshot.save();
                    snapshot.translate(&gtk4::graphene::Point::new(0., ((if index % 2 == 0 { -20. } else { 20. }) * (1. - eased)) as f32));
                    snapshot.push_opacity(eased);
                    obj.snapshot_child(&digit, snapshot);
                    snapshot.pop();
                    snapshot.restore();
                } else {
                    obj.snapshot_child(&digit, snapshot);
                }
                index = if space { 0 } else { index + 1 };
                child = digit.next_sibling();
            }
        }
    }
}

glib::wrapper! {
    pub struct AnimatedCode(ObjectSubclass<imp::AnimatedCode>)
        @extends gtk4::Widget, gtk4::Box,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget, gtk4::Orientable;
}

impl AnimatedCode {
    pub fn new() -> Self { glib::Object::builder().build() }

    pub fn set_code(&self, text: &str, animate: bool, boxed: bool) {
        let imp = self.imp();
        if !animate {
            if let Some(tick) = imp.tick.borrow_mut().take() { tick.remove(); }
            if imp.started.replace(None).is_some() { self.queue_draw(); }
        }
        if *imp.text.borrow() == text && imp.boxed.get() == boxed { return; }
        let had_code = !imp.text.borrow().is_empty();
        *imp.text.borrow_mut() = text.into();
        imp.boxed.set(boxed);
        if let Some(tick) = imp.tick.borrow_mut().take() { tick.remove(); }
        imp.started.set(None);
        while let Some(child) = self.first_child() { self.remove(&child); }
        self.set_spacing(if boxed { 4 } else { 0 });
        for character in text.chars() {
            let label = gtk4::Label::new(Some(&character.to_string()));
            if character == ' ' { label.add_css_class("code-space"); }
            if boxed { label.add_css_class("boxed-digit"); }
            self.append(&label);
        }
        if animate && had_code && self.is_mapped() {
            if let Some(clock) = self.frame_clock() {
                imp.started.set(Some(clock.frame_time()));
                let tick = self.add_tick_callback(|code, clock| {
                    let imp = code.imp();
                    if clock.frame_time() - imp.started.get().unwrap_or(0) >= 950_000 {
                        imp.started.set(None);
                        imp.tick.borrow_mut().take();
                        code.queue_draw();
                        return glib::ControlFlow::Break;
                    }
                    code.queue_draw();
                    glib::ControlFlow::Continue
                });
                *imp.tick.borrow_mut() = Some(tick);
            }
        }
        self.queue_draw();
    }
}

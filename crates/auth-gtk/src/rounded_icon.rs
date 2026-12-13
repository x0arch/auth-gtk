use gtk4::{glib, prelude::*, subclass::prelude::*};
use libadwaita::prelude::BinExt;
mod imp {
    use super::*;
    #[derive(Default)]
    pub struct RoundedIcon;
    #[glib::object_subclass]
    impl ObjectSubclass for RoundedIcon {
        const NAME: &'static str = "AuthenticatorRoundedIcon";
        type Type = super::RoundedIcon;
        type ParentType = libadwaita::Bin;
    }
    impl ObjectImpl for RoundedIcon {
        fn constructed(&self) {
            self.parent_constructed();
            // A Bin's default layout manager bypasses WidgetImpl::measure and
            // lets a picture's natural size move the adjacent title.
            self.obj().set_layout_manager(None::<gtk4::LayoutManager>);
        }
    }
    impl libadwaita::subclass::prelude::BinImpl for RoundedIcon {}
    impl WidgetImpl for RoundedIcon {
        fn measure(&self, _: gtk4::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (36, 36, -1, -1)
        }
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(child) = self.obj().child() {
                child.allocate(width, height, baseline, None);
            }
        }
        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let obj = self.obj();
            let rect = gtk4::graphene::Rect::new(0., 0., obj.width() as f32, obj.height() as f32);
            snapshot.push_rounded_clip(&gtk4::gsk::RoundedRect::from_rect(rect, 8.));
            if obj.has_css_class("item-logo-fallback") {
                snapshot.append_color(
                    &gtk4::gdk::RGBA::new(36. / 255., 33. / 255., 43. / 255., 1.),
                    &rect,
                );
                if let Some(child) = obj.child() {
                    let bounds = child.compute_bounds(&*obj).unwrap_or(rect);
                    snapshot.push_mask(gtk4::gsk::MaskMode::Alpha);
                    obj.snapshot_child(&child, snapshot);
                    snapshot.pop();
                    let angle = 214.94_f32.to_radians();
                    let (dx, dy) = (angle.sin(), -angle.cos());
                    let length = bounds.width() * dx.abs() + bounds.height() * dy.abs();
                    let (cx, cy) = (
                        bounds.x() + bounds.width() / 2.,
                        bounds.y() + bounds.height() / 2.,
                    );
                    let stops = [
                        gtk4::gsk::ColorStop::new(0.3141, "#6d4aff".parse().unwrap()),
                        gtk4::gsk::ColorStop::new(0.4907, "#b578d9".parse().unwrap()),
                        gtk4::gsk::ColorStop::new(0.6647, "#f9af94".parse().unwrap()),
                        gtk4::gsk::ColorStop::new(0.7968, "#ffd580".parse().unwrap()),
                    ];
                    snapshot.append_linear_gradient(
                        &bounds,
                        &gtk4::graphene::Point::new(cx - dx * length / 2., cy - dy * length / 2.),
                        &gtk4::graphene::Point::new(cx + dx * length / 2., cy + dy * length / 2.),
                        &stops,
                    );
                    snapshot.pop();
                }
            } else {
                self.parent_snapshot(snapshot);
            }
            snapshot.pop();
        }
    }
}
glib::wrapper! {
    pub struct RoundedIcon(ObjectSubclass<imp::RoundedIcon>)
        @extends gtk4::Widget, libadwaita::Bin,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}
impl RoundedIcon {
    pub fn new() -> Self {
        glib::Object::builder().build()
    }
}

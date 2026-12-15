use crate::{animated_card::AnimatedCard, item_row::ItemRow};
use auth_core::Database;
use gtk4::subclass::prelude::ObjectSubclassIsExt;
use gtk4::{FlowBox, GestureDrag, gdk, glib, prelude::*};
use libadwaita::prelude::BinExt;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

struct Session {
    id: String,
    original: Vec<(String, i64)>,
    grid_size: (i32, i32),
    slots: Vec<(usize, f64, f64)>,
}

pub struct GridDrag {
    rows: Weak<RefCell<Vec<ItemRow>>>,
    grid: glib::WeakRef<FlowBox>,
    toast: glib::WeakRef<libadwaita::ToastOverlay>,
    db: Database,
    session: RefCell<Option<Session>>,
    pointer: Cell<Option<(f64, f64)>>,
    preview_layer: glib::WeakRef<gtk4::Fixed>,
    preview: RefCell<Option<gtk4::Picture>>,
    hotspot: Cell<(f64, f64)>,
    scroll: glib::WeakRef<gtk4::ScrolledWindow>,
    scroll_speed: Cell<f64>,
    scroll_timer: RefCell<Option<gtk4::TickCallbackId>>,
}

// Reorder by the destination slot. Using the initial direction makes a reverse
// move skip the old position once the neighboring cards have changed places.
fn reorder<T>(items: &mut Vec<T>, from: usize, to: usize, synced: impl Fn(&T) -> bool) -> bool {
    if from >= items.len() || to >= items.len() {
        return false;
    }
    let moving = items.remove(from);
    let before = to.checked_sub(1).map(|i| synced(&items[i]));
    let after = items.get(to).map(&synced);
    let synced = synced(&moving);
    let valid = match (before, after) {
        (None, Some(next)) => next == synced,
        (Some(previous), None) => previous == synced,
        (Some(previous), Some(next)) if previous == next => previous == synced,
        _ => true,
    };
    items.insert(if valid { to } else { from }, moving);
    valid
}

impl GridDrag {
    pub fn new(
        db: Database,
        rows: &Rc<RefCell<Vec<ItemRow>>>,
        grid: &FlowBox,
        toast: &libadwaita::ToastOverlay,
    ) -> Rc<Self> {
        grid.set_sort_func(|a, b| {
            let key = |child: &gtk4::FlowBoxChild| {
                child
                    .child()
                    .and_downcast::<AnimatedCard>()
                    .map(|card| card.imp().sort_order.get())
                    .unwrap_or(i64::MAX)
            };
            key(a).cmp(&key(b)).into()
        });
        let overlay = grid
            .ancestor(gtk4::Overlay::static_type())
            .and_downcast::<gtk4::Overlay>();
        let preview_layer = glib::WeakRef::new();
        if let Some(overlay) = &overlay {
            let layer = gtk4::Fixed::new();
            layer.set_can_target(false);
            layer.set_hexpand(true);
            layer.set_vexpand(true);
            overlay.add_overlay(&layer);
            overlay.set_measure_overlay(&layer, false);
            overlay.set_clip_overlay(&layer, true);
            preview_layer.set(Some(&layer));
        }
        let scroll = grid
            .ancestor(gtk4::ScrolledWindow::static_type())
            .and_downcast::<gtk4::ScrolledWindow>();
        let controller = Rc::new(Self {
            rows: Rc::downgrade(rows),
            grid: grid.downgrade(),
            toast: toast.downgrade(),
            db,
            session: RefCell::new(None),
            pointer: Cell::new(None),
            preview_layer,
            preview: RefCell::new(None),
            hotspot: Cell::new((0., 0.)),
            scroll: scroll
                .as_ref()
                .map_or_else(glib::WeakRef::new, |s| s.downgrade()),
            scroll_speed: Cell::new(0.0),
            scroll_timer: RefCell::new(None),
        });
        let start = Rc::new(Cell::new(None));
        if let Some(window) = grid.ancestor(gtk4::Window::static_type()) {
            let origin = start.clone();
            let keys = gtk4::EventControllerKey::new();
            keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
            let weak = Rc::downgrade(&controller);
            keys.connect_key_pressed(move |_, key, _, _| {
                if key == gdk::Key::Escape
                    && let Some(drag) = weak.upgrade()
                    && drag.session.borrow().is_some()
                {
                    origin.set(None);
                    drag.cancel();
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
            window.add_controller(keys);
        }
        // A compositor drag takes keyboard focus away from the window on Wayland.
        // Keep reordering local so Escape can restore the snapshot before release.
        let gesture = GestureDrag::new();
        gesture.set_button(gdk::BUTTON_PRIMARY);
        gesture.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let origin = start.clone();
        gesture.connect_drag_begin(move |_, x, y| origin.set(Some((x, y))));
        let drag = controller.clone();
        gesture.connect_drag_update(move |gesture, dx, dy| {
            let Some((x, y)) = start.get() else { return };
            let Some(grid) = drag.grid.upgrade() else {
                return;
            };
            if drag.session.borrow().is_none() {
                if !grid.drag_check_threshold(0, 0, dx as i32, dy as i32) {
                    return;
                }
                if drag.begin(x, y).is_none() {
                    start.set(None);
                    return;
                }
                gesture.set_state(gtk4::EventSequenceState::Claimed);
            }
            drag.update(x + dx, y + dy);
        });
        let drag = controller.clone();
        gesture.connect_cancel(move |_, _| drag.cancel());
        let drag = controller.clone();
        gesture.connect_drag_end(move |_, _, _| {
            if drag.session.borrow().is_some() && !drag.commit() {
                drag.cancel();
            }
        });
        grid.add_controller(gesture);
        controller
    }

    fn start_scroll_timer(self: &Rc<Self>) {
        let Some(scroll) = self.scroll.upgrade() else {
            return;
        };
        if self.scroll_timer.borrow().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let last = Cell::new(None);
        let id = scroll.add_tick_callback(move |scroll, clock| {
            let Some(drag) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let now = clock.frame_time();
            let elapsed = (now - last.replace(Some(now)).unwrap_or(now)).clamp(0, 50_000);
            let speed = drag.scroll_speed.get();
            if speed != 0.0 {
                let adjustment = scroll.vadjustment();
                let previous = adjustment.value();
                let maximum = (adjustment.upper() - adjustment.page_size()).max(adjustment.lower());
                adjustment.set_value(
                    (previous + speed * elapsed as f64 / 1_000_000.)
                        .clamp(adjustment.lower(), maximum),
                );
                if let Some((x, y)) = drag.pointer.get() {
                    drag.preview_at(x, y + adjustment.value() - previous);
                }
            }
            glib::ControlFlow::Continue
        });
        *self.scroll_timer.borrow_mut() = Some(id);
    }

    fn stop_scroll_timer(&self) {
        self.scroll_speed.set(0.0);
        if let Some(id) = self.scroll_timer.borrow_mut().take() {
            id.remove();
        }
    }

    pub fn attach(self: &Rc<Self>, row: &ItemRow) {
        let Some(card) = row.container.parent() else {
            return;
        };
        row.container
            .imp()
            .sort_order
            .set(row.item.borrow().sort_order);
        card.set_overflow(gtk4::Overflow::Visible);
    }

    fn begin(self: &Rc<Self>, x: f64, y: f64) -> Option<()> {
        let grid = self.grid.upgrade()?;
        let rows = self.rows.upgrade()?;
        let rows = rows.borrow();
        let card = grid.child_at_pos(x as i32, y as i32)?;
        let mut visible = rows
            .iter()
            .filter(|row| row.container.parent().is_some_and(|p| p.is_child_visible()));
        visible.nth(1)?;
        let moving = rows
            .iter()
            .find(|row| row.container.parent().as_ref() == Some(card.upcast_ref()))?;
        let bounds = card.compute_bounds(&grid)?;
        self.hotspot
            .set((x - bounds.x() as f64, y - bounds.y() as f64));
        if let (Some(layer), Some(content)) =
            (self.preview_layer.upgrade(), moving.container.child())
        {
            let paintable = gtk4::WidgetPaintable::new(Some(&content));
            let preview = gtk4::Picture::for_paintable(&paintable);
            preview.set_can_target(false);
            preview.set_can_shrink(true);
            preview.set_content_fit(gtk4::ContentFit::Fill);
            preview.set_size_request(card.width(), card.height());
            layer.put(&preview, 0., 0.);
            self.preview.replace(Some(preview));
        }
        self.session.replace(Some(Session {
            slots: Vec::new(),
            grid_size: (0, 0),
            id: moving.item.borrow().id().to_string(),
            original: rows
                .iter()
                .map(|row| {
                    let item = row.item.borrow();
                    (item.id().into(), item.sort_order)
                })
                .collect(),
        }));
        for row in rows.iter() {
            row.container.track_reordering(&grid);
        }
        card.set_opacity(0.5);
        Some(())
    }

    fn update(self: &Rc<Self>, x: f64, y: f64) {
        let Some(grid) = self.grid.upgrade() else {
            return;
        };
        let point = gtk4::graphene::Point::new(x as f32, y as f32);
        if let Some(layer) = self.preview_layer.upgrade()
            && let Some(p) = grid.compute_point(&layer, &point)
        {
            self.move_preview(p.x() as f64, p.y() as f64);
        }
        if let Some(scroll) = self.scroll.upgrade()
            && let Some(p) = grid.compute_point(&scroll, &point)
        {
            self.scroll_speed.set(if p.y() < 48. {
                -400.
            } else if p.y() > scroll.height() as f32 - 48. {
                400.
            } else {
                0.
            });
        }
        if self.scroll_speed.get() == 0. {
            self.stop_scroll_timer();
        } else {
            self.start_scroll_timer();
        }
        self.preview_at(x, y);
    }

    fn move_preview(&self, x: f64, y: f64) {
        if let (Some(layer), Some(preview)) =
            (self.preview_layer.upgrade(), self.preview.borrow().as_ref())
        {
            let (hotspot_x, hotspot_y) = self.hotspot.get();
            layer.move_(preview, x - hotspot_x, y - hotspot_y);
            preview.set_visible(true);
        }
    }

    fn preview_at(&self, x: f64, y: f64) -> bool {
        let mut session = self.session.borrow_mut();
        let Some(active) = session.as_mut() else {
            return false;
        };
        self.pointer.set(Some((x, y)));
        let (Some(rows), Some(grid)) = (self.rows.upgrade(), self.grid.upgrade()) else {
            return false;
        };
        let size = (grid.width(), grid.height());
        // Reordering changes the occupants, not the physical grid slots.
        if active.slots.is_empty() || active.grid_size != size {
            active.grid_size = size;
            active.slots.clear();
            let mut indices = Vec::new();
            for (index, row) in rows.borrow().iter().enumerate() {
                let Some(child) = row.container.parent() else {
                    continue;
                };
                if !child.is_child_visible() {
                    continue;
                }
                let Some(rect) = child.compute_bounds(&grid) else {
                    continue;
                };
                indices.push(index);
                active.slots.push((
                    index,
                    (rect.x() + rect.width() / 2.) as f64,
                    (rect.y() + rect.height() / 2.) as f64,
                ));
            }
            active
                .slots
                .sort_by(|a, b| a.2.total_cmp(&b.2).then_with(|| a.1.total_cmp(&b.1)));
            for (slot, index) in active.slots.iter_mut().zip(indices) {
                slot.0 = index;
            }
        }
        let distance = |slot: &(usize, f64, f64)| (x - slot.1).powi(2) + (y - slot.2).powi(2);
        let target = active
            .slots
            .iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .map(|s| s.0);
        let Some(index) = target else {
            return false;
        };
        {
            let mut rows = rows.borrow_mut();
            let Some(from) = rows
                .iter()
                .position(|row| row.item.borrow().id() == active.id)
            else {
                return false;
            };
            if from == index {
                return true;
            }
            if !reorder(&mut rows, from, index, |row| {
                row.item.borrow().sync_metadata.is_some()
            }) {
                return false;
            }
            for (order, row) in rows.iter().enumerate() {
                row.item.borrow_mut().sort_order = order as i64;
                row.container.imp().sort_order.set(order as i64);
                if (from.min(index)..=from.max(index)).contains(&order) {
                    row.container.queue_draw();
                }
            }
        }
        drop(session);
        grid.invalidate_sort();
        true
    }

    fn commit(&self) -> bool {
        let Some(rows) = self.rows.upgrade() else {
            return false;
        };
        let ids = rows
            .borrow()
            .iter()
            .map(|row| row.item.borrow().id().to_string())
            .collect::<Vec<_>>();
        if let Err(error) = self.db.set_item_order(&ids) {
            log::error!("Could not save account order: {error}");
            if let Some(toast) = self.toast.upgrade() {
                toast.add_toast(libadwaita::Toast::new("Could not save account order"));
            }
            self.cancel();
            return false;
        }
        self.session.take();
        self.finish();
        true
    }

    fn finish(&self) {
        self.stop_scroll_timer();
        self.pointer.set(None);
        if let Some(preview) = self.preview.take() {
            if let Some(layer) = self.preview_layer.upgrade() {
                layer.remove(&preview);
            }
        }
        if let Some(rows) = self.rows.upgrade() {
            for row in rows.borrow().iter() {
                row.container.set_pressed(false);
                if let Some(card) = row.container.parent() {
                    card.set_opacity(1.);
                }
                row.container.finish_reordering();
            }
        }
    }

    pub fn cancel(&self) {
        let Some(session) = self.session.take() else {
            return;
        };
        if let Some(rows) = self.rows.upgrade() {
            {
                let mut rows = rows.borrow_mut();
                for row in rows.iter() {
                    let mut item = row.item.borrow_mut();
                    if let Some((_, order)) =
                        session.original.iter().find(|(id, _)| id == item.id())
                    {
                        item.sort_order = *order;
                        row.container.imp().sort_order.set(*order);
                    }
                }
                rows.sort_by_key(|row| {
                    session
                        .original
                        .iter()
                        .position(|(id, _)| id == row.item.borrow().id())
                        .unwrap_or(usize::MAX)
                });
            }
            if let Some(grid) = self.grid.upgrade() {
                grid.invalidate_sort();
            }
        }
        self.finish();
    }
}

impl Drop for GridDrag {
    fn drop(&mut self) {
        self.stop_scroll_timer();
    }
}

#[cfg(test)]
mod tests {
    fn reordered_ids(items: &[(String, bool)], source: &str, to: usize) -> Option<Vec<String>> {
        let from = items.iter().position(|(id, _)| id == source)?;
        let mut order = items.to_vec();
        let valid = super::reorder(&mut order, from, to, |item| item.1);
        if !valid {
            assert_eq!(order, items);
        }
        valid.then(|| order.into_iter().map(|(id, _)| id).collect())
    }

    fn items() -> Vec<(String, bool)> {
        vec![
            ("a".into(), true),
            ("b".into(), true),
            ("c".into(), false),
            ("d".into(), false),
        ]
    }
    #[test]
    fn moves_up_and_down_within_groups() {
        assert_eq!(
            reordered_ids(&items(), "b", 0).unwrap(),
            ["b", "a", "c", "d"]
        );
        assert_eq!(
            reordered_ids(&items(), "c", 3).unwrap(),
            ["a", "b", "d", "c"]
        );
    }
    #[test]
    fn rejects_crossing_sync_groups_and_unknown_accounts() {
        assert!(reordered_ids(&items(), "a", 3).is_none());
        assert!(reordered_ids(&items(), "d", 0).is_none());
        assert!(reordered_ids(&items(), "missing", 0).is_none());
    }
    #[test]
    fn can_return_to_original_slot_from_either_direction() {
        let original: Vec<_> = ["a", "b", "c", "d"]
            .into_iter()
            .map(|id| (id.into(), false))
            .collect();
        for (source, to, back) in [("a", 3, 0), ("d", 0, 3), ("b", 2, 1)] {
            let moved = reordered_ids(&original, source, to).unwrap();
            let moved_items = moved.into_iter().map(|id| (id, false)).collect::<Vec<_>>();
            assert_eq!(
                reordered_ids(&moved_items, source, back).unwrap(),
                ["a", "b", "c", "d"]
            );
        }
    }
    #[test]
    fn repeated_hover_and_drop_on_own_slot_keep_order() {
        let moved = reordered_ids(&items(), "b", 0).unwrap();
        let moved_items: Vec<_> = moved
            .into_iter()
            .map(|id| {
                let synced = id == "a" || id == "b";
                (id, synced)
            })
            .collect();
        assert_eq!(
            reordered_ids(&moved_items, "b", 0).unwrap(),
            ["b", "a", "c", "d"]
        );
        assert_eq!(
            reordered_ids(&items(), "a", 0).unwrap(),
            ["a", "b", "c", "d"]
        );
    }
}

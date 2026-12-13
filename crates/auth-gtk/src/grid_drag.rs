use crate::item_row::ItemRow;
use auth_core::Database;
use gtk4::{DragSource, DropTarget, FlowBox, gdk, glib, prelude::*};
use libadwaita::prelude::BinExt;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};

struct Session {
    id: String,
    original: Vec<(String, i64)>,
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
    scroll_speed: Rc<Cell<f64>>,
    scroll_timer: RefCell<Option<glib::SourceId>>,
}

// Reorder by the destination slot. Using the initial direction makes a reverse
// move skip the old position once the neighboring cards have changed places.
fn reordered_ids(items: &[(String, bool)], source: &str, to: usize) -> Option<Vec<String>> {
    let from = items.iter().position(|(id, _)| id == source)?;
    if to >= items.len() {
        return None;
    }
    let mut order = items.to_vec();
    let moving = order.remove(from);
    order.insert(to, moving);
    let synced = order[to].1;
    let before = to.checked_sub(1).map(|i| order[i].1);
    let after = order.get(to + 1).map(|item| item.1);
    let valid = match (before, after) {
        (None, Some(next)) => next == synced,
        (Some(previous), None) => previous == synced,
        (Some(previous), Some(next)) if previous == next => previous == synced,
        _ => true,
    };
    valid.then(|| order.into_iter().map(|(id, _)| id).collect())
}

impl GridDrag {
    pub fn new(
        db: Database,
        rows: &Rc<RefCell<Vec<ItemRow>>>,
        grid: &FlowBox,
        toast: &libadwaita::ToastOverlay,
    ) -> Rc<Self> {
        let weak_rows = Rc::downgrade(rows);
        grid.set_sort_func(move |a, b| {
            let Some(rows) = weak_rows.upgrade() else {
                return gtk4::Ordering::Equal;
            };
            let rows = rows.borrow();
            let key = |child: &gtk4::FlowBoxChild| {
                rows.iter()
                    .find(|row| row.container.parent().as_ref() == Some(child.upcast_ref()))
                    .map(|row| row.item.borrow().sort_order)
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
        let scroll_speed = Rc::new(Cell::new(0.0));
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
            scroll_speed: scroll_speed.clone(),
            scroll_timer: RefCell::new(None),
        });
        if let Some(overlay) = overlay {
            let motion = gtk4::DropControllerMotion::new();
            motion.set_name(Some("card-drag-preview"));
            motion.set_propagation_phase(gtk4::PropagationPhase::Capture);
            let weak = Rc::downgrade(&controller);
            motion.connect_motion(move |_, x, y| {
                if let Some(drag) = weak.upgrade() {
                    drag.move_preview(x, y);
                }
            });
            let weak = Rc::downgrade(&controller);
            motion.connect_enter(move |_, x, y| {
                if let Some(drag) = weak.upgrade() {
                    drag.move_preview(x, y);
                }
            });
            let weak = Rc::downgrade(&controller);
            motion.connect_leave(move |_| {
                if let Some(drag) = weak.upgrade() {
                    if let Some(preview) = drag.preview.borrow().as_ref() {
                        preview.set_visible(false);
                    }
                }
            });
            overlay.add_controller(motion);
        }
        // A single target uses the grid's stable cell geometry. Moving cards are
        // painted with an offset, so their animation cannot move the drop target.
        let target = DropTarget::new(String::static_type(), gdk::DragAction::MOVE);
        let weak = Rc::downgrade(&controller);
        target.connect_accept(move |_, _| {
            weak.upgrade()
                .is_some_and(|drag| drag.session.borrow().is_some())
        });
        let weak = Rc::downgrade(&controller);
        target.connect_enter(move |_, x, y| {
            if weak.upgrade().is_some_and(|drag| drag.preview_at(x, y)) {
                gdk::DragAction::MOVE
            } else {
                gdk::DragAction::empty()
            }
        });
        let weak = Rc::downgrade(&controller);
        target.connect_motion(move |_, x, y| {
            if weak.upgrade().is_some_and(|drag| drag.preview_at(x, y)) {
                gdk::DragAction::MOVE
            } else {
                gdk::DragAction::empty()
            }
        });
        let weak = Rc::downgrade(&controller);
        target.connect_drop(move |_, value, x, y| {
            let Some(drag) = weak.upgrade() else {
                return false;
            };
            let Ok(source) = value.get::<String>() else {
                return false;
            };
            let is_local = drag
                .session
                .borrow()
                .as_ref()
                .is_some_and(|session| session.id == source);
            is_local && drag.preview_at(x, y) && drag.commit()
        });
        grid.add_controller(target);

        if let Some(scroll) = scroll {
            let motion = gtk4::DropControllerMotion::new();
            let direction = scroll_speed.clone();
            motion.connect_motion(move |motion, _, y| {
                let height = motion.widget().map(|widget| widget.height()).unwrap_or(0) as f64;
                direction.set(if y < 48.0 {
                    -12.0
                } else if y > height - 48.0 {
                    12.0
                } else {
                    0.0
                });
            });
            let direction = scroll_speed;
            motion.connect_leave(move |_| direction.set(0.0));
            scroll.add_controller(motion);
        }
        controller
    }

    fn start_scroll_timer(self: &Rc<Self>) {
        if self.scroll_timer.borrow().is_some() || self.scroll.upgrade().is_none() {
            return;
        }
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local(Duration::from_millis(30), move || {
            let Some(drag) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let Some(scroll) = drag.scroll.upgrade() else {
                drag.scroll_timer.borrow_mut().take();
                return glib::ControlFlow::Break;
            };
            if drag.session.borrow().is_none() {
                drag.scroll_timer.borrow_mut().take();
                return glib::ControlFlow::Break;
            }
            let speed = drag.scroll_speed.get();
            if speed != 0.0 {
                let adjustment = scroll.vadjustment();
                let previous = adjustment.value();
                let maximum =
                    (adjustment.upper() - adjustment.page_size()).max(adjustment.lower());
                adjustment.set_value((previous + speed).clamp(adjustment.lower(), maximum));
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
        card.set_overflow(gtk4::Overflow::Visible);
        let source = DragSource::new();
        source.set_actions(gdk::DragAction::MOVE);
        source.set_button(gdk::BUTTON_PRIMARY);
        let id = row.item.borrow().id().to_string();
        let controller = self.clone();
        source.connect_prepare(move |source, x, y| {
            controller.cancel();
            let rows = controller.rows.upgrade()?;
            let grid = controller.grid.upgrade()?;
            let rows = rows.borrow();
            if rows.len() <= 1 || !rows.iter().any(|row| row.item.borrow().id() == id) {
                return None;
            }
            controller.session.replace(Some(Session {
                id: id.clone(),
                original: rows
                    .iter()
                    .map(|row| {
                        let item = row.item.borrow();
                        (item.id().into(), item.sort_order)
                    })
                    .collect(),
            }));
            let moving = rows.iter().find(|row| row.item.borrow().id() == id)?;
            if let (Some(layer), Some(card), Some(content)) = (
                controller.preview_layer.upgrade(),
                source.widget(),
                moving.container.child(),
            ) {
                // Keep the live preview in the same surface as the grid. A native
                // drag surface bypasses window opacity and changes the timer colors.
                let paintable = gtk4::WidgetPaintable::new(Some(&content));
                let preview = gtk4::Picture::for_paintable(&paintable);
                preview.set_can_target(false);
                preview.set_can_shrink(true);
                preview.set_content_fit(gtk4::ContentFit::Fill);
                preview.set_size_request(card.width(), card.height());
                let point = card.compute_point(&layer, &gtk4::graphene::Point::new(0., 0.))?;
                layer.put(&preview, point.x() as f64, point.y() as f64);
                controller.hotspot.set((x, y));
                controller.preview.replace(Some(preview));
                let transparent = gdk::MemoryTexture::new(
                    1,
                    1,
                    gdk::MemoryFormat::R8g8b8a8,
                    &glib::Bytes::from_static(&[0, 0, 0, 0]),
                    4,
                );
                source.set_icon(Some(&transparent), 0, 0);
            } else if let Some(card) = source.widget() {
                let preview = gtk4::WidgetPaintable::new(Some(&card)).current_image();
                source.set_icon(Some(&preview), x as i32, y as i32);
            }
            for row in rows.iter() {
                row.container.track_reordering(&grid);
                if row.item.borrow().id() == id {
                    if let Some(card) = row.container.parent() {
                        card.set_opacity(0.5);
                    }
                }
            }
            controller.start_scroll_timer();
            Some(gdk::ContentProvider::for_value(&id.to_value()))
        });
        let controller = self.clone();
        source.connect_drag_end(move |_, _, _| controller.cancel());
        card.add_controller(source);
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
        if self.session.borrow().is_none() {
            return false;
        }
        self.pointer.set(Some((x, y)));
        let (Some(rows), Some(grid)) = (self.rows.upgrade(), self.grid.upgrade()) else {
            return false;
        };
        let mut slots = rows
            .borrow()
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let child = row.container.parent()?;
                if !child.is_child_visible() {
                    return None;
                }
                let rect = child.compute_bounds(&grid)?;
                Some((
                    index,
                    (rect.x() + rect.width() / 2.) as f64,
                    (rect.y() + rect.height() / 2.) as f64,
                ))
            })
            .collect::<Vec<_>>();
        let visible_indices = slots.iter().map(|(index, _, _)| *index).collect::<Vec<_>>();
        // GTK may deliver another motion before allocating the new order.
        // Sort the physical slots independently of their current occupant.
        slots.sort_by(|a, b| a.2.total_cmp(&b.2).then_with(|| a.1.total_cmp(&b.1)));
        let target = slots
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                let distance =
                    |slot: &(usize, f64, f64)| (x - slot.1).powi(2) + (y - slot.2).powi(2);
                distance(a).total_cmp(&distance(b))
            })
            .map(|(slot, _)| visible_indices[slot]);
        let Some(index) = target else {
            return false;
        };
        self.preview_index(index)
    }

    fn preview_index(&self, index: usize) -> bool {
        let Some(source) = self
            .session
            .borrow()
            .as_ref()
            .map(|session| session.id.clone())
        else {
            return false;
        };
        let Some(rows) = self.rows.upgrade() else {
            return false;
        };
        {
            let mut rows = rows.borrow_mut();
            let items: Vec<_> = rows
                .iter()
                .map(|row| {
                    let item = row.item.borrow();
                    (item.id().into(), item.sync_metadata.is_some())
                })
                .collect();
            let Some(order) = reordered_ids(&items, &source, index) else {
                return false;
            };
            if rows
                .iter()
                .zip(&order)
                .all(|(row, id)| row.item.borrow().id() == id)
            {
                return true;
            }
            rows.sort_by_key(|row| {
                order
                    .iter()
                    .position(|id| id == row.item.borrow().id())
                    .unwrap_or(usize::MAX)
            });
            for (order, row) in rows.iter().enumerate() {
                row.item.borrow_mut().sort_order = order as i64;
            }
        }
        if let Some(grid) = self.grid.upgrade() {
            grid.invalidate_sort();
        }
        for row in rows.borrow().iter() {
            row.container.queue_draw();
        }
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
    use super::reordered_ids;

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

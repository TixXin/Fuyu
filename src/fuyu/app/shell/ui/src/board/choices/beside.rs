use app_kit::{Size, Theme, context_menu::MenuSpec, unit};
use gpui::{Bounds, Pixels, Window, point, px, size};

use super::{Board, Target};

type Rect = Bounds<Pixels>;

const MENU_LIMIT: f32 = 360.0;

impl Board {
    pub(super) fn beside(
        &self,
        target: &Target,
        mut anchor: Rect,
        spec: &MenuSpec,
        theme: &Theme,
        window: &Window,
    ) -> Rect {
        let width = px(self.room.width as f32);
        let room = Bounds::new(self.origin, size(width, px(self.board_room().height as f32)))
            .intersect(&window.fully_visible_bounds());
        let view = Bounds::new(self.origin, size(width, px(self.view_height() as f32)))
            .intersect(&room);
        let drawn = target.place(self);
        let card = drawn.intersect(&view);
        if card.is_empty() {
            return anchor;
        }
        let span = self.spots.get(target.id()).map_or(card, |spot| {
            let offset = point(px(spot.left as f32), px((spot.top - self.down) as f32));
            let settled = Bounds::new(self.origin + offset, drawn.size);
            drawn.union(&settled).intersect(&view)
        });

        let rem = window.rem_size();
        let gap = theme.space(Size::S).to_pixels(rem);
        let limit = unit(MENU_LIMIT).to_pixels(rem);
        let pointer = anchor.size.width <= px(1.0);
        let left = span.left() - room.left();
        let right = room.right() - span.right();
        let use_left = if left.min(right) >= limit + gap {
            pointer && anchor.left() < card.center().x
        } else {
            left > right
        };

        let rows: usize = spec.groups.iter().map(|group| group.items.len() + 1).sum();
        let height = theme.control_height(Size::L).to_pixels(rem) * rows as f32;
        let above = span.top() - room.top();
        let below = room.bottom() - span.bottom();
        if !pointer || left.max(right) < limit + gap {
            if below >= height {
                anchor.origin.y = span.top();
                anchor.size.height = span.size.height;
                return anchor;
            }
            if above >= height {
                anchor.origin.y = span.top();
                anchor.size.height = room.bottom() - span.top();
                return anchor;
            }
        }

        if use_left {
            let width = (left - gap).clamp(px(0.0), limit);
            anchor.origin.x = (span.left() - gap - width).max(room.left());
            anchor.size.width = width;
        } else {
            anchor.origin.x = span.right() + gap;
            anchor.size.width = anchor.size.width.min((right - gap).max(px(0.0)));
        }
        anchor
    }
}

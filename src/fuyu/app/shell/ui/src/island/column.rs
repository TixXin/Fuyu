use app_kit::Theme;
use app_shell_core::bar::{
    column::{ColumnRow, ROW_HEIGHT, column},
    items::{Offered, Zone, arrange},
    lanes::Side,
};
use gpui::{AnyElement, Context};

use super::Island;
use crate::bar::Bar;

impl Island {
    pub(super) fn plan_column(&mut self) {
        let scale = self.settings.collapsed_scale;
        let panel = self.panel_size();
        let target = self.settings.side_height.target(panel.height, 1.0, scale);
        let limit = (self.room.height - 32.0).max(1.0) / scale;
        let offered: Vec<_> = self.trail.iter().map(|entry| {
            let zone = match entry.side {
                _ if entry.center => Zone::Center,
                Side::Left => Zone::Left,
                Side::Right => Zone::Right,
            };
            Offered::new(&entry.key, zone, entry.rank)
        }).collect();
        let mut placements = arrange(&offered, &self.settings.bar_items);
        placements.sort_by_key(|item| item.zone);
        let mut rows = Vec::new();
        let mut shown = Vec::new();
        let mut more = Vec::new();
        for placement in placements.into_iter().filter(|item| !item.hidden) {
            let Some(at) = offered.iter().position(|entry| entry.id == placement.id) else { continue };
            if placement.in_more {
                more.push(at);
            } else {
                rows.push(ColumnRow { key: placement.id, height: ROW_HEIGHT, grows: false });
                shown.push(at);
            }
        }
        if !more.is_empty() && self.settings.shows_more {
            rows.push(ColumnRow { key: String::new(), height: ROW_HEIGHT, grows: false });
        }
        let most = target.unwrap_or(limit).min(limit);
        let placed = column(&rows, most);
        more.extend(shown.drain(placed.shown.len().min(shown.len())..));
        self.plan.left = shown;
        self.plan.right.clear();
        self.plan.center.clear();
        self.plan.held = None;
        if !self.settings.shows_more {
            more.clear();
        }
        self.plan.more = more;
        self.column_height = target.unwrap_or(placed.height).min(limit) * scale;
    }

    pub(super) fn draw_column(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        Bar {
            trail: &self.trail,
            plan: &self.plan,
            settings: &self.settings,
            height: self.column_height,
            notch: None,
            line: None,
            middle: None,
            turn: Default::default(),
            buttons: &self.aiming.buttons,
            items: &self.peek.item_spots,
            routes: self.trail_routes(),
        }.vertical(theme, cx)
    }
}

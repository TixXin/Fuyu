use app_shell_core::pages::layout::Dock;
use gpui::App;

use super::{Bridge, HOME, PageLayout, WingEdge};

impl Bridge {
    pub(in crate::plugins) fn wing_busy_for_welcome(&self, layout: &PageLayout, cx: &App) -> bool {
        let sides = self.wing_sides();
        let dock = layout.dock(HOME, sides);
        let edge = match dock {
            Dock::Top => return false,
            Dock::Left => WingEdge::Left,
            Dock::Right => WingEdge::Right,
        };
        if let Some(wing) = self.wings.sides.borrow().get(&edge) {
            let wing = wing.read(cx);
            return wing.is_open() && wing.active().is_some_and(|page| wing.has(&page.key));
        }
        self.owners.borrow().iter().any(|(at, owner)| {
            self.wings.window_of(at) == Some(*owner) && layout.dock(&at.name(), sides) == dock
        })
    }
}

#[cfg(test)]
mod tests;

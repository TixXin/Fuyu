use app_kernel::PagePress;
use app_render::Event;
use fuyu_api::Point;
use gpui::EntityId;

use super::{At, Bridge};

pub(in crate::plugins) enum Origin {
    Placeholder,
    Installed(PagePress),
}

pub(super) fn guarded(at: &At, event: &Event) -> bool {
    matches!(event, Event::Act(_) | Event::Press { .. })
        && matches!(at.surface.point, Point::IslandPage | Point::Window | Point::Widget)
}

impl Bridge {
    pub(super) fn press_origin(&self, at: &At, source: EntityId) -> Option<Origin> {
        if self.failed.try_borrow().ok()?.contains(at) {
            return Some(Origin::Placeholder);
        }
        let refresh = self.refresh.try_borrow().ok()?;
        let owner = refresh.shown_owner(at, source)?;
        self.kernel()?.page_press(&at.plugin, owner).map(Origin::Installed)
    }

    pub(in crate::plugins) fn page_pressed(&self, at: At, source: EntityId, origin: Option<Origin>, event: Event) {
        let Some(origin) = origin else { return };
        if self.face(&at).is_none_or(|(view, _)| view.entity_id() != source) {
            return;
        }
        let (act, seal) = match event {
            Event::Act(act) => (act, String::new()),
            Event::Press { act, seal } => (act, seal),
            _ => return,
        };
        match origin {
            Origin::Placeholder => {
                self.retry_failed(&at, &act.action);
            }
            Origin::Installed(press) => {
                if let Some(kernel) = self.kernel() {
                    kernel.press_page(&at.plugin, &press, at.surface, act, seal);
                }
            }
        }
    }
}

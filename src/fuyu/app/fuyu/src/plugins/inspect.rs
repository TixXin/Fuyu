use app_kernel::Status;
use app_shell_core::arbiter::{attention::Cause, banner::Banner};
use app_shell_ui::Island;
use fuyu_api::{Point, UserAct};
use fuyu_view::Action;
use serde_json::json;

use super::bridge::{At, Bridge};
use super::bridge::answer::Answers;
use super::bridge::waiting_rows::BannerRows;

pub(super) struct DrawnBanner {
    pub(super) revision: u64,
    pub(super) answers: Option<Box<Answers>>,
    pub(super) rows: Option<BannerRows>,
    body: Option<Body>,
}

struct Body {
    on: Action,
    travels: bool,
}

impl DrawnBanner {
    pub(super) fn new(revision: u64) -> Self {
        Self { revision, answers: None, rows: None, body: None }
    }
}

fn waits_for_answer(banner: &Banner) -> bool {
    banner.is_request()
        || banner.cause == Cause::NeedsAnswer
        || banner.buttons.iter().any(|button| !button.travels())
}

impl Bridge {
    pub(super) fn drawn_revision(&self, at: &At) -> Option<u64> {
        self.drawn.borrow().get(at).map(|drawn| drawn.revision)
    }

    pub(super) fn forget_inspection(&self, at: &At) {
        if let Some(drawn) = self.drawn.borrow_mut().get_mut(at) {
            drawn.body = None;
        }
    }

    pub(super) fn offer_inspection(&self, at: &At, island: &Island, on: Action) {
        if !on.is_empty()
            && let Some(banner) = island.desk().banners().banner(&at.plugin, &at.surface.id)
            && waits_for_answer(banner)
            && let Some(drawn) = self.drawn.borrow_mut().get_mut(at)
            && drawn.revision == banner.revision
        {
            drawn.body = Some(Body { on, travels: banner.travels() });
        }
    }

    pub(super) fn inspect(&self, banner: &Banner, action: &str) -> bool {
        if banner.revision == 0 || action.is_empty() || !waits_for_answer(banner) {
            return false;
        }
        let at = At::new(&banner.plugin, Point::Banner, &banner.id);
        let drawn = self.drawn.borrow();
        let Some(card) = drawn.get(&at) else { return false };
        let Some(body) = &card.body else { return false };
        if card.revision != banner.revision || body.on.0 != action
            || body.travels != banner.travels() || (!body.travels && !self.active(&at))
            || self.failed.borrow().contains(&at)
        {
            return false;
        }
        let Some(kernel) = self.kernel() else { return false };
        if !matches!(kernel.status(&at.plugin), Some(Status::Running | Status::Idle))
            || kernel.banner_revision(&at.plugin, &at.surface.id) != Some(card.revision)
        {
            return false;
        }
        let value = json!({ "intent": "inspect", "revision": card.revision.to_string() });
        let act = UserAct::new(body.on.clone()).with_value(Some(value));
        kernel.act(&at.plugin, at.surface, act);
        true
    }
}

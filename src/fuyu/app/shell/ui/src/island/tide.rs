use app_kit::{Theme, Tone};
use app_shell_core::arbiter::tide::{is_urgent, level, next_change};
use app_shell_native::Outline;
use gpui::{AnyElement, Context, IntoElement};

use super::{Face, Island, now};
use crate::outline;

const DEPTH: f32 = 0.36;
const SHALLOW: f32 = 0.18;
const UNDER_WORDS: f32 = 0.6;
const HALF: f64 = 0.5;

impl Island {
    fn deadline(&self) -> Option<f64> {
        if !self.reminders.settings.tide || self.picture.is_some() || self.is_hidden() || self.desk.is_quiet() {
            return None;
        }
        self.desk.banners().next_deadline()
    }

    pub(super) fn tide_due_at(&self, at: f64) -> Option<f64> {
        next_change(self.deadline()?, at)
    }

    pub(super) fn draw_tide(&self, theme: &Theme, shape: Outline, cx: &Context<Self>) -> Option<AnyElement> {
        if self.is_open() || matches!(self.face, Face::Panel | Face::Strip) {
            return None;
        }
        let level = level(self.deadline()?, now(cx))?;
        let color = theme.tone(if is_urgent(level) { Tone::Danger } else { Tone::Warn });
        let (height, depth) = if self.stands_still(cx) {
            (1.0, if level < HALF { SHALLOW } else { DEPTH })
        } else {
            (level as f32, DEPTH)
        };
        let depth = if self.face == Face::Bar { depth } else { depth * UNDER_WORDS };
        Some(outline::water(shape, height, color.opacity(depth)).into_any_element())
    }
}

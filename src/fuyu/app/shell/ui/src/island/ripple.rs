use app_kit::{Theme, Tone, ripple::{LASTS_MS, REACH, rings}};
use app_shell_native::Outline;
use gpui::{AnyElement, Context, IntoElement};

use super::{Island, now};
use crate::outline;

const STILL: (f32, f32) = (4.0, 0.7);

#[derive(Default)]
pub(super) struct Ripple(Option<(Tone, f64)>, bool);

impl Ripple {
    pub(super) fn is_moving(&self, at: f64) -> bool {
        !self.1 && self.0.is_some_and(|(_, since)| at - since < LASTS_MS)
    }

    pub(super) fn due_at(&self) -> Option<f64> {
        self.0.map(|(_, since)| since + LASTS_MS)
    }

    pub(super) fn finish(&mut self, at: f64) {
        self.0.take_if(|(_, since)| at - *since >= LASTS_MS);
    }
}

impl Island {
    pub(super) fn start_ripple(&mut self, plugin: &str, id: &str, at: f64, cx: &Context<Self>) {
        if self.picture.is_some() || self.is_open() || self.is_tucked() {
            return;
        }
        let tone = self.notices.iter().find(|one| one.banner.is(plugin, id)).map(|one| one.tone).unwrap_or_default();
        let tone = if matches!(tone, Tone::Plain | Tone::Dim) { Tone::Info } else { tone };
        self.ripple = Ripple(Some((tone, at)), self.stands_still(cx));
    }

    fn shows_ripple(&self) -> bool {
        self.ripple.0.is_some() && self.picture.is_none() && !self.is_hidden() && !self.lets_through() && !self.is_open()
    }

    pub(super) fn ripple_area(&self, shape: Outline) -> Option<Outline> {
        (cfg!(target_os = "windows") && self.shows_ripple()).then(|| outline::grown(shape, REACH + 2.0))
    }

    pub(super) fn draw_ripple(&self, theme: &Theme, shape: Outline, cx: &Context<Self>) -> Option<AnyElement> {
        let (tone, since) = self.ripple.0.filter(|_| self.shows_ripple())?;
        let color = theme.tone(tone);
        let shown: Vec<_> = if self.ripple.1 {
            vec![STILL]
        } else {
            rings(now(cx) - since).into_iter().flatten().collect()
        };
        let drawn = shown.into_iter().map(|(spread, opacity)| (outline::grown(shape, spread + 1.0), color.opacity(opacity)));
        Some(outline::rings(drawn.collect()).into_any_element())
    }
}

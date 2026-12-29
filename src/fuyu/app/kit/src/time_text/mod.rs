pub(crate) mod clock;
pub(crate) mod system;

use gpui::{App, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder};

pub use clock::Clock;

use crate::{control::{Lettered, even_digits}, live::{now_ms, wake_in}, theme::{Paint, Size, Theme}};

#[derive(IntoElement)]
pub struct TimeText {
    id: gpui::ElementId,
    clock: Clock,
    size: Option<Size>,
    paint: Option<Paint>,
    bold: bool,
    measured: bool,
}

impl TimeText {
    pub fn new(id: impl Into<gpui::ElementId>, clock: Clock) -> Self {
        Self { id: id.into(), clock, size: None, paint: None, bold: false, measured: false }
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = Some(size);
        self
    }

    pub fn paint(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = Some(paint.into());
        self
    }

    pub fn bold(mut self, bold: bool) -> Self {
        self.bold = bold;
        self
    }

    pub fn measured(mut self, measured: bool) -> Self {
        self.measured = measured;
        self
    }
}

struct ZoneWatch {
    _subs: [Subscription; 2],
}

pub fn refresh_zone(cx: &mut App) -> bool {
    system::refresh(cx)
}

pub(crate) fn watch_zone(window: &mut Window, cx: &mut App) {
    let _ = window.use_keyed_state("time-zone-watch", cx, |window, cx| {
        let on_active = cx.observe_window_activation(window, |_, window, cx| {
            if window.is_window_active() && system::refresh(cx) {
                window.refresh();
            }
        });
        let on_visible = window.observe_window_visibility(|visibility, window, cx| {
            if visibility.is_visible() && system::refresh(cx) {
                window.refresh();
            }
        });
        ZoneWatch { _subs: [on_active, on_visible] }
    });
}

pub(crate) fn read(id: impl Into<gpui::ElementId>, clock: &Clock, theme: &Theme, window: &mut Window, cx: &mut App) -> SharedString {
    said(id, clock, false, theme, window, cx)
}

fn said(id: impl Into<gpui::ElementId>, clock: &Clock, measured: bool, theme: &Theme, window: &mut Window, cx: &mut App) -> SharedString {
    watch_zone(window, cx);
    let current = system::cached(cx);
    let zone = clock::named(theme.zone.as_deref(), &current.zone);
    let now = now_ms(cx);
    let reading = clock.read(now, theme.lang, &zone, current.hour12);
    let next = if measured { clock.resized_in(now, theme.lang, &zone, current.hour12) } else { reading.next };
    let next = if clock.follows_system(now) { Some(next.map_or(system::RECHECK, |next| next.min(system::RECHECK))) } else { next };
    wake_in(id, next.map(clock::capped), window, cx);
    reading.text.into()
}

impl RenderOnce for TimeText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let text = said((self.id.clone(), "wake"), &self.clock, self.measured, &theme, window, cx);
        div()
            .id(self.id)
            .role(Role::Time)
            .aria_label(text.clone())
            .flex_none()
            .whitespace_nowrap()
            .font_features(even_digits())
            .when_some(self.size, |made, size| made.sized(&theme, size))
            .when_some(self.paint, |made, paint| made.text_color(theme.paint(paint)))
            .when(self.bold, |made| made.font_weight(FontWeight::SEMIBOLD))
            .child(text)
    }
}

#[cfg(test)]
mod tests;

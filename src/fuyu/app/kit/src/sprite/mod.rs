use std::{sync::Arc, time::Duration};

use gpui::{App, Bounds, ContentMask, Corners, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, point, prelude::FluentBuilder, px, size};

use crate::{reach::Reached, 
    Lang, Theme, control::Ring, icon::Icon, image::{Got, Seen, Shown, Trouble, Wanted, picture},
    live::{now_ms, wake_in}, theme::{Size, Tone, lively, unit},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub column: u16,
    pub row: u16,
    pub millis: u16,
}

#[derive(IntoElement)]
pub struct Sprite {
    id: ElementId,
    name: SharedString,
    atlas: SharedString,
    cell: (u16, u16),
    action: SharedString,
    frames: Vec<Frame>,
    height: u16,
}

impl Sprite {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, atlas: impl Into<SharedString>, cell: (u16, u16), action: impl Into<SharedString>, frames: Vec<Frame>) -> Self {
        Self { id: id.into(), name: name.into(), atlas: atlas.into(), cell, action: action.into(), frames, height: 0 }
    }

    pub fn height(mut self, height: u16) -> Self {
        self.height = height;
        self
    }
}

#[derive(Default)]
struct Playback {
    action: SharedString,
    atlas: SharedString,
    visible: bool,
    paused: bool,
    elapsed: u64,
    last: Option<u64>,
}

impl Playback {
    fn step(&mut self, now: u64, still: bool, frames: &[Frame]) -> (usize, Option<Duration>) {
        if still || frames.len() < 2 {
            self.last = None;
            self.elapsed = 0;
            return (0, None);
        }
        let running = self.visible && !self.paused;
        if let Some(last) = self.last.replace(now) {
            self.elapsed = self.elapsed.saturating_add(now.saturating_sub(last));
        }
        if !running {
            self.last = None;
        }
        let delay = |frame: &Frame| u64::from(frame.millis.max(20));
        let whole: u64 = frames.iter().map(delay).sum();
        self.elapsed %= whole;
        let mut rest = self.elapsed;
        for (index, frame) in frames.iter().enumerate() {
            let long = delay(frame);
            if rest < long {
                return (index, running.then(|| Duration::from_millis(long - rest)));
            }
            rest -= long;
        }
        (0, None)
    }
}

fn fits(frame: &Frame, (w, h): (u16, u16), width: u32, height: u32) -> bool {
    w > 0 && h > 0 && (u32::from(frame.column) + 1) * u32::from(w) <= width && (u32::from(frame.row) + 1) * u32::from(h) <= height
}

fn tile(bounds: Bounds<Pixels>, frame: Frame, (w, h): (u16, u16), shown: &Shown, window: &mut Window) {
    let (wide, high) = (bounds.size.width, bounds.size.height);
    let offset = point(bounds.left() - wide * f32::from(frame.column), bounds.top() - high * f32::from(frame.row));
    let atlas = Bounds::new(offset, size(wide * (shown.width as f32 / f32::from(w)), high * (shown.height as f32 / f32::from(h))));
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        let _ = window.paint_image(bounds, atlas, Corners::all(px(0.0)), Arc::clone(&shown.image), 0, false);
    });
}

impl RenderOnce for Sprite {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let seen = window.use_keyed_state((self.id.clone(), "atlas"), cx, |_, cx| Seen::new(cx));
        let state = window.use_keyed_state((self.id.clone(), "play"), cx, |_, _| Playback::default());
        let cell = self.cell;
        let high = f32::from(if self.height == 0 { cell.1 } else { self.height });
        let wide = high * f32::from(cell.0) / f32::from(cell.1.max(1));
        let longest = (wide.max(high) * window.scale_factor() * 12.0).clamp(512.0, 2048.0);
        let wanted = Wanted::within(self.atlas.clone(), longest);
        let token = Seen::holding(&seen, std::slice::from_ref(&wanted), cx);
        let got = picture(&wanted, &token, seen.entity_id(), cx);
        let (image, trouble) = match got {
            Got::Here(shown) if !self.frames.is_empty() && self.frames.iter().all(|f| fits(f, cell, shown.width, shown.height)) => (Some(shown), None),
            Got::Here(_) => (None, Some(Trouble::Broken)),
            Got::Coming => (None, None),
            Got::Failed(reason) => (None, Some(reason)),
        };
        let now = now_ms(cx);
        let still = cx.reduce_motion() || !lively(cx) || image.is_none();
        let (index, wait) = state.update(cx, |play, _| {
            if play.action != self.action || play.atlas != self.atlas {
                *play = Playback { action: self.action, atlas: self.atlas, visible: play.visible, ..Playback::default() };
            }
            play.step(now, still, &self.frames)
        });
        wake_in((self.id.clone(), "step"), wait, window, cx);
        let frame = self.frames.get(index).copied();
        let toggle = self.frames.len() > 1 && !still;
        let paused = state.read(cx).paused;
        let watch = state.clone();
        let drawing = canvas(
            move |bounds, window, cx| {
                let visible = !bounds.is_empty() && window.content_mask().bounds.intersects(&bounds);
                if visible != watch.read(cx).visible {
                    watch.update(cx, |play, _| {
                        play.visible = visible;
                        play.last = None;
                    });
                    cx.defer(move |cx| watch.update(cx, |_, cx| cx.notify()));
                }
            },
            move |bounds, (), window, _| {
                if let (Some(shown), Some(frame)) = (image, frame) {
                    tile(bounds, frame, cell, &shown, window);
                }
            },
        ).size_full();
        let status = match (theme.lang, paused) {
            (Lang::Zh, true) => "已暂停，按回车继续",
            (Lang::Zh, false) => "播放中，按回车暂停",
            (Lang::En, true) => "Paused, press Enter to resume",
            (Lang::En, false) => "Playing, press Enter to pause",
        };
        div().id(self.id).role(if toggle { Role::Button } else { Role::Image }).aria_label(self.name)
            .flex_none().relative().w(unit(wide)).max_w_full().overflow_hidden()
            .map(|mut made| {
                made.style().aspect_ratio = Some(wide / high.max(1.0));
                made
            })
            .child(drawing)
            .when_some(trouble, |made, trouble| made.aria_description(trouble.word().shared(theme.lang))
                .child(div().absolute().inset_0().flex().items_center().justify_center().child(Icon::new("image-off").size(Size::S).paint(Tone::Dim))))
            .when(toggle, |made| made.aria_value(status).tab_index(0).tab_stop(true).ring(&theme).cursor_pointer()
                .on_activate(move |_, _, cx| {
                    cx.stop_propagation();
                    state.update(cx, |play, cx| {
                        play.paused = !play.paused;
                        play.last = None;
                        cx.notify();
                    });
                }))
    }
}

#[cfg(test)]
mod tests;

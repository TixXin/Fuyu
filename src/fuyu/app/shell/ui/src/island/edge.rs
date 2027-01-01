use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::Duration};

use app_kit::{Theme, Tone, edge_light::{LASTS_MS, TALL, glow, strip}};
use app_shell_core::arbiter::banner::Room;
use app_shell_native::{Kind, Outline, Panel, Pixels as Area, Point as Spot, nearest};
use gpui::{
    Animation, AnimationExt, AppContext, Bounds, Context, IntoElement, ParentElement, Render, Styled, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div, point, px, size,
};

use super::{Island, now, tags::{Key, key_of}};
use crate::host::Notice;

const AGAIN_MS: f64 = 60_000.0;
const APART_MS: f64 = 10_000.0;
const KEPT: usize = 32;

#[derive(Default)]
pub(super) struct Edge {
    lit: VecDeque<(Key, f64)>,
}

impl Edge {
    fn may_light(&mut self, key: Key, at: f64) -> bool {
        let too_soon = self.lit.iter().any(|(known, since)| at - since < if *known == key { AGAIN_MS } else { APART_MS });
        if too_soon {
            return false;
        }
        self.lit.truncate(KEPT - 1);
        self.lit.push_front((key, at));
        true
    }
}

pub struct EdgeLight {
    tone: Tone,
}

impl EdgeLight {
    pub fn new(tone: Tone) -> Self {
        Self { tone }
    }
}

impl Render for EdgeLight {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let light = strip(theme.tone(self.tone));
        if cx.reduce_motion() {
            return div().size_full().child(light.opacity(glow(0.0, true))).into_any_element();
        }
        let once = Animation::new(lasts());
        div().size_full().child(light.with_animation("edge-light", once, |light, share| light.opacity(glow(share, false)))).into_any_element()
    }
}

fn lasts() -> Duration {
    Duration::from_secs_f64(LASTS_MS / 1_000.0)
}

impl Island {
    pub(super) fn wants_edge_light(&self) -> bool {
        self.reminders.settings.edge && self.picture.is_none()
    }

    pub(super) fn light_edge(&mut self, notice: &Notice, cx: &mut Context<Self>) {
        let banner = &notice.banner;
        let kept_back = self.desk.is_quiet() || self.desk.room() != Room::Open;
        if !self.wants_edge_light() || !self.fullscreen.here || !kept_back || self.reminders.settings.paused
            || !banner.stays() || !self.desk.switches(&banner.plugin).interrupts
            || self.desk.wishes_off(&banner.plugin, &banner.id)
        {
            return;
        }
        let Some(area) = self.top_edge() else { return };
        if self.edge.may_light(key_of(banner), now(cx)) {
            Self::show_edge(notice.tone, area, cx);
        }
    }

    fn top_edge(&self) -> Option<Area> {
        let frame = self.seat.as_ref()?.panel.frame();
        let middle = Spot { x: frame.left + frame.width() / 2, y: frame.top };
        let screens = (self.put.ground()?.screens)();
        let screen = nearest(&screens, app_shell_native::Spot::At(middle))?;
        Some(Area::new(screen.area.left, screen.area.top, screen.area.width(), (TALL * screen.scale).round() as i32))
    }

    fn show_edge(tone: Tone, area: Area, cx: &mut Context<Self>) {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(area.width() as f32), px(TALL)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            focus: false,
            show: false,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            ..WindowOptions::default()
        };
        cx.spawn(async move |_, cx| {
            let slot = Rc::new(RefCell::new(None));
            let kept = Rc::clone(&slot);
            let opening = cx.update(|cx| cx.open_window(options, move |window: &mut Window, cx| {
                *kept.borrow_mut() = Panel::adopt(window, Kind::Popup, Rc::new(|_| {})).ok();
                cx.new(|_| EdgeLight::new(tone))
            }));
            let Ok(window) = opening.await else { return };
            if let Some(panel) = slot.borrow().as_ref() {
                panel.soon(move |panel| {
                    panel.pass_through(true);
                    panel.fit(area);
                    panel.outline(&[Outline { width: area.width() as f32 / panel.scale(), height: TALL, ..Outline::default() }]);
                    panel.show(true);
                });
            }
            cx.background_executor().timer(lasts()).await;
            drop(window.update(cx, |_, window, _| window.remove_window()));
        }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_thing_lights_the_edge_once_and_a_burst_does_not_blink() {
        let mut edge = Edge::default();
        let key = |id: &str| ("a".to_owned(), id.to_owned());
        assert!(edge.may_light(key("one"), 0.0));
        assert!(!edge.may_light(key("one"), 30_000.0));
        assert!(!edge.may_light(key("two"), 5_000.0));
        assert!(edge.may_light(key("two"), 11_000.0));
        assert!(edge.may_light(key("one"), 80_000.0));
    }
}

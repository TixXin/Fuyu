use app_kit::{
    Reached, Size, Theme, Tone, Tween,
    droplet::{ACROSS, DEEPEST, FALLS_MS, GAP, RETURNS_MS, pose},
    icon::{Icon, IconSource},
    lively, unit,
};
use app_shell_core::arbiter::form::DROP_HELD_MS;
use app_shell_native::Outline;
use gpui::{
    AnyElement, Context, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, point, prelude::FluentBuilder, px,
};

use super::{Island, now, tags::Key};
use crate::{letters::lettered, words::{Word, named}};

const BETWEEN: f32 = 10.0;
const WIDE: f32 = 220.0;
const EDGE: f32 = 8.0;
const SEEN_THROUGH: f32 = 0.6;
const SETTLES_MS: f64 = 40.0;

struct Drop {
    key: Key,
    label: SharedString,
    icon: IconSource,
    tone: Tone,
    since: f64,
    back: Option<f64>,
    middle: Tween,
    wide: Tween,
}

#[derive(Default)]
pub(super) struct Drops {
    list: Vec<Drop>,
    over: Option<Key>,
    slides: Option<(f64, (f32, f32))>,
}

impl Drops {
    pub(super) fn is_moving(&self, at: f64) -> bool {
        self.list.iter().any(|drop| match drop.back {
            Some(back) => at - back < RETURNS_MS,
            None => at - drop.since < FALLS_MS,
        })
    }

    pub(super) fn due_at(&self) -> Option<f64> {
        let backs = self.list.iter().filter_map(|drop| drop.back).map(|back| back + RETURNS_MS);
        backs.chain(self.slides.map(|(until, _)| until)).min_by(f64::total_cmp)
    }

    fn lay_out(&mut self, at: f64, cx: &Context<Island>) {
        self.slides.take_if(|(until, _)| at >= *until);
        let before = self.reach();
        let over = self.over.clone();
        let wide = |drop: &Drop| if over.as_ref() == Some(&drop.key) { WIDE } else { ACROSS };
        let whole = self.list.iter().map(wide).sum::<f32>() + BETWEEN * self.list.len().saturating_sub(1) as f32;
        let mut left = -whole / 2.0;
        let mut slides = false;
        for drop in &mut self.list {
            let width = wide(drop);
            slides |= (drop.middle.target(), drop.wide.target()) != (left + width / 2.0, width);
            drop.middle.aim(left + width / 2.0, cx);
            drop.wide.aim(width, cx);
            left += width + BETWEEN;
        }
        if let Some(before) = before.filter(|_| slides) {
            self.slides = Some((at + Theme::of(cx).motion.slide.as_secs_f64() * 1_000.0 + SETTLES_MS, before));
        }
    }

    fn reach(&self) -> Option<(f32, f32)> {
        let sides = |drop: &Drop| {
            let (middle, half) = (drop.middle.target(), drop.wide.target() / 2.0);
            (middle - half, middle + half)
        };
        let still_there = self.slides.map(|(_, reach)| reach).filter(|_| !self.list.is_empty());
        self.list.iter().map(sides).chain(still_there).reduce(|one, two| (one.0.min(two.0), one.1.max(two.1)))
    }
}

impl Island {
    pub(super) fn sync_drops(&mut self, cx: &Context<Self>) {
        let at = now(cx);
        let still = self.stands_still(cx);
        let wanted = self.dripping();
        let shown = self.drop_place(self.drawn.unwrap_or_default()).is_some();
        self.drops.list.retain(|drop| drop.back.is_none_or(|back| shown && !still && at - back < RETURNS_MS));
        for drop in self.drops.list.iter_mut().filter(|drop| !wanted.contains(&drop.key)) {
            drop.back.get_or_insert(at);
        }
        if still || !shown {
            self.drops.list.retain(|drop| drop.back.is_none());
        }
        for key in wanted {
            let Some(notice) = self.notices.iter().find(|one| one.banner.is(&key.0, &key.1)) else { continue };
            let banner = &notice.banner;
            let title: SharedString = if banner.title.is_empty() { &banner.body } else { &banner.title }.clone().into();
            let label = named(&title, if banner.title.is_empty() { "" } else { &banner.body }, Self::theme(cx).lang);
            let label: SharedString = label.replace('\n', " ").into();
            let icon = notice.icon.clone().unwrap_or_else(|| {
                IconSource::Name(if banner.stays() { "message-circle-question-mark" } else { "bell" }.into())
            });
            let tone = if banner.stays() { Tone::Warn } else { notice.tone };
            if let Some(drop) = self.drops.list.iter_mut().find(|drop| drop.key == key && drop.back.is_none()) {
                (drop.label, drop.icon, drop.tone) = (label, icon, tone);
                continue;
            }
            let since = if still { at - FALLS_MS } else { at };
            let last = self.drops.list.last().map_or(0.0, |drop| drop.middle.target() + (drop.wide.target() + ACROSS) / 2.0 + BETWEEN);
            self.drops.list.push(Drop {
                key, label, icon, tone, since, back: None, middle: Tween::new(last), wide: Tween::new(ACROSS),
            });
        }
        let here = |over: &mut Key| !self.drops.list.iter().any(|drop| drop.key == *over && drop.back.is_none());
        let mut over = self.drops.over.take();
        over.take_if(here);
        self.drops.over = over.filter(|_| shown);
        self.drops.lay_out(at, cx);
    }

    pub(super) fn hold_drop(&mut self, at: f64) {
        if let Some((plugin, id)) = &self.drops.over {
            self.desk.hold_parked(plugin, id, at + DROP_HELD_MS);
        }
    }

    fn drop_place(&self, shape: Outline) -> Option<(f32, f32, bool)> {
        if !self.hangs_things() {
            return None;
        }
        let above = self.put.stage().is_anchored_below();
        let tags = self.tags_area(shape).map_or(0.0, |area| area.height);
        let edge = if above { shape.top - tags } else { shape.top + shape.height + tags };
        Some((shape.left + shape.width / 2.0, edge, above))
    }

    pub(super) fn drops_area(&self, shape: Outline) -> Option<Outline> {
        let (left, right) = self.drops.reach()?;
        let (middle, edge, above) = self.drop_place(shape)?;
        let height = GAP + ACROSS + DEEPEST;
        Some(Outline {
            left: middle + left,
            top: if above { edge - height } else { edge },
            width: right - left,
            height,
            radii: if above { [ACROSS / 2.0, ACROSS / 2.0, 0.0, 0.0] } else { [0.0, 0.0, ACROSS / 2.0, ACROSS / 2.0] },
            ..Outline::default()
        })
    }

    pub(super) fn draw_drops(&self, theme: &Theme, shape: Outline, ground: &[(f32, Hsla)], window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.drops.reach()?;
        let (middle, edge, above) = self.drop_place(shape)?;
        let near = if above { ground.first() } else { ground.last() };
        let seen_through = near.is_none_or(|(_, color)| color.a < SEEN_THROUGH);
        let body = near.map(|(_, color)| *color).filter(|_| !seen_through).unwrap_or(theme.colors.popup);
        let flows = !seen_through && self.tags_area(shape).is_none();
        let at = now(cx);
        let room = self.room.width as f32;
        let made: Vec<_> = self.drops.list.iter().map(|drop| {
            let x = (middle + drop.middle.now(window, cx)).clamp(EDGE + ACROSS / 2.0, room - EDGE - ACROSS / 2.0);
            Self::draw_drop(drop, (x, edge, above), (at, flows), body, theme, window, cx)
        }).collect();
        Some(lettered(theme)
            .id("drops")
            .role(Role::Group)
            .aria_label(Word::Drops.shared(theme.lang))
            .absolute().size_full().top_0().left_0()
            .children(made.into_iter().flatten().flatten())
            .into_any_element())
    }

    fn draw_drop(
        drop: &Drop, (x, edge, above): (f32, f32, bool), (at, flows): (f64, bool), body: Hsla,
        theme: &Theme, window: &Window, cx: &mut Context<Self>,
    ) -> [Option<AnyElement>; 2] {
        let pose = pose(at - drop.since, drop.back.map(|back| at - back));
        let rests = pose.is_resting() && drop.back.is_none();
        let flowing = (flows && !rests).then(|| {
            canvas(|_, _, _| (), move |bounds, (), window, _| {
                pose.paint(bounds.origin + point(px(x), px(edge)), above, body, bounds, window);
            }).absolute().top_0().left_0().size_full().into_any_element()
        });
        let share = if flows { f32::from(pose.is_apart()) } else { ((pose.centre + ACROSS / 2.0) / (GAP + ACROSS)).clamp(0.0, 1.0) };
        if share <= 0.0 {
            return [flowing, None];
        }
        let wide = drop.wide.now(window, cx);
        let down = if flows { pose.centre } else { GAP + ACROSS / 2.0 };
        let top = if above { edge - down } else { edge + down } - ACROSS / 2.0;
        let open = wide > ACROSS + 1.0;
        let colors = &theme.colors;
        let (focus, over) = (colors.focus, colors.edge_over);
        let (key, hovered, typed) = (drop.key.clone(), drop.key.clone(), drop.key.clone());
        let ball = div()
            .id(SharedString::from(format!("drop {}#{}", drop.key.0, drop.key.1)))
            .role(Role::Button)
            .aria_label(drop.label.clone())
            .aria_description(Word::DropHint.shared(theme.lang))
            .tab_index(0).tab_stop(lively(cx) && drop.back.is_none())
            .absolute().left(px(x - wide / 2.0)).top(px(top)).w(px(wide)).h(px(ACROSS))
            .opacity(share)
            .overflow_hidden()
            .flex().items_center().gap(unit(6.0))
            .map(|made| if open { made.px(unit(8.0)) } else { made.justify_center() })
            .rounded(px(ACROSS / 2.0))
            .when(rests || !flows, |made| made.bg(body))
            .border_1().border_color(if rests { colors.edge } else { gpui::transparent_black() })
            .text_size(theme.text_size(Size::S)).text_color(colors.text)
            .cursor_pointer()
            .hover(move |style| style.border_color(over))
            .focus_visible(move |style| style.border_color(focus))
            .child(div().flex_none().child(Icon::new(drop.icon.clone()).size(Size::S).paint(drop.tone)))
            .when(open, |made| made.child(div().flex_1().min_w_0().truncate().child(drop.label.clone())))
            .on_hover(cx.listener(move |island, inside: &bool, window, cx| {
                island.over_drop(&hovered, *inside, window, cx);
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_activate(cx.listener(move |island, _, window, cx| {
                cx.stop_propagation();
                island.pull_tag(key.clone(), window, cx);
            }))
            .on_key_down(cx.listener(move |island, event: &gpui::KeyDownEvent, window, cx| {
                let stroke = &event.keystroke;
                if !stroke.modifiers.modified() && matches!(stroke.key.as_str(), "up" | "delete" | "backspace") {
                    cx.stop_propagation();
                    island.put_off_tag(typed.clone(), window, cx);
                }
            }));
        [flowing, Some(ball.into_any_element())]
    }

    fn over_drop(&mut self, key: &Key, inside: bool, window: &mut Window, cx: &mut Context<Self>) {
        if inside {
            self.drops.over = Some(key.clone());
        } else if self.drops.over.as_ref() == Some(key) {
            self.hold_drop(now(cx));
            self.drops.over = None;
        } else {
            return;
        }
        self.changed(window, cx);
    }
}

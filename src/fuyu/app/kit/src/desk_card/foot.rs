use gpui::{AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px};

use super::stuck::stuck;
use crate::{reach::Reached, control::{Lettered, Press, Ring, Tip, by_keyboard, clipped}, icon::Icon, popup::{notify_later, watch_bounds}, theme::{Size, Theme, Tone, lively, unit}, tween::Tween};

pub(super) const HIGH: f32 = 34.0;
pub(super) const GAP: f32 = 12.0;
const CAPSULE: f32 = 28.0;
const APART: f32 = 10.0;
const NAMED_BACK: f32 = 96.0;
const WIDEST_BACK: f32 = 200.0;
const ROUND: f32 = 20.0;
const ROUND_ABOVE: f32 = 16.0;

pub(super) type OnFoot = Box<dyn FnOnce(f32, &mut Window, &mut App) -> AnyElement>;

pub(super) struct Back {
    pub(super) label: SharedString,
    pub(super) name: SharedString,
    pub(super) press: Press,
}

pub(super) struct Hint {
    pub(super) text: SharedString,
    pub(super) held: bool,
}

#[derive(IntoElement)]
pub(super) struct Foot {
    pub(super) wide: Pixels,
    pub(super) foot: Option<OnFoot>,
    pub(super) above: Option<AnyElement>,
    pub(super) hint: Option<Hint>,
    pub(super) back: Option<Back>,
}

struct Unfold {
    over: bool,
    words: Pixels,
    along: Tween,
}

impl RenderOnce for Foot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { wide, foot, above, hint, back } = self;
        let theme = Theme::of(cx);
        let one = f32::from(window.rem_size()) / 16.0;
        let side = if back.is_some() || hint.is_some() { CAPSULE + APART } else { 0.0 };
        let room = f32::from(wide) / one - GAP * 2.0 - side * 2.0;
        let ground = theme.colors.base;
        let foot = foot.map(|draw| stuck(draw(room, window, cx), ROUND, ground));
        let above = above.map(|child| stuck(div().pt(unit(2.0)).px(unit(2.0)).child(child), ROUND_ABOVE, ground));
        let middle = window.use_keyed_state("middle", cx, |_, _| px(0.0));
        let across = *middle.read(cx);
        let watched = middle.clone();
        let measure = watch_bounds(move |bounds, cx| watched.update(cx, |across, cx| {
            if *across != bounds.size.width {
                *across = bounds.size.width;
                notify_later(cx);
            }
        }));
        let whole = f32::from(wide) / one;
        let edge = (whole - f32::from(across) / one) * 0.5;
        let hint = hint.filter(|_| across > px(0.0)).map(|hint| unfolding(hint, Beside { edge, whole, one }, window, cx));
        let back = back.filter(|_| across > px(0.0)).map(|back| backing(back, Beside { edge, whole, one }, window, cx));
        div()
            .absolute()
            .inset_0()
            .child(
                div().absolute().bottom_0().left(unit(GAP)).right(unit(GAP)).flex().items_end()
                    .child(div().flex_1().min_w(unit(side)))
                    .child(div().flex_none().relative().flex().flex_col().items_center().child(measure).children(above).children(foot))
                    .child(div().flex_1().min_w(unit(side))),
            )
            .children(hint)
            .children(back)
    }
}

#[derive(Clone, Copy)]
struct Beside {
    edge: f32,
    whole: f32,
    one: f32,
}

fn capsule(theme: &Theme) -> Div {
    div().absolute().h(unit(CAPSULE)).rounded_full().occlude().bg(theme.colors.base).shadow(vec![theme.sheet_rim()])
}

fn backing(Back { label, name, press }: Back, Beside { edge, whole, .. }: Beside, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let theme = Theme::of(cx);
    let room = edge - APART - GAP;
    let is_named = room >= NAMED_BACK;
    let widest = if is_named { room.min(WIDEST_BACK) } else { CAPSULE };
    let (words, tip) = if is_named { clipped("back", label, window, cx) } else { (div(), label) };
    let over = theme.colors.press;
    capsule(&theme)
        .id("back")
        .role(Role::Button)
        .aria_label(name)
        .left(unit((whole - edge + APART).min(whole - GAP - widest)))
        .bottom(unit((HIGH - CAPSULE) * 0.5))
        .min_w(unit(CAPSULE))
        .max_w(unit(widest))
        .flex()
        .items_center()
        .justify_center()
        .gap(unit(4.0))
        .when(is_named, |made| made.px(unit(12.0)))
        .sized(&theme, Size::S)
        .text_color(theme.colors.dim)
        .ring(&theme)
        .focusable()
        .tab_stop(lively(cx))
        .cursor_pointer()
        .hover(move |style| style.bg(over))
        .on_activate(move |_, window, cx| press(window, cx))
        .child(Icon::new("chevron-left").size(Size::S))
        .when(is_named, |made| made.child(words))
        .tip(tip, &theme)
}

fn unfolding(Hint { text, held }: Hint, Beside { edge, whole, one }: Beside, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let theme = Theme::of(cx);
    let state = window.use_keyed_state("hint", cx, |_, _| Unfold { over: false, words: px(0.0), along: Tween::new(0.0) });
    let handle = window.use_keyed_state("hint-focus", cx, |_, cx| cx.focus_handle()).read(cx).clone();
    let ringed = by_keyboard(&handle, window);
    let (shown, words) = state.update(cx, |state, cx| {
        state.along.aim(if state.over || held || ringed { 1.0 } else { 0.0 }, cx);
        (state.along.now(window, cx), state.words)
    });
    let (seen, hovered) = (state.clone(), state);
    let measure = watch_bounds(move |bounds, cx| seen.update(cx, |state, cx| {
        if state.words != bounds.size.width {
            state.words = bounds.size.width;
            notify_later(cx);
        }
    }));
    let is_raised = f32::from(words) / one > edge - APART - GAP - CAPSULE;
    let said = div()
        .h_full()
        .w(words * shown)
        .flex_none()
        .relative()
        .overflow_hidden()
        .opacity(shown)
        .child(
            div().absolute().top_0().h_full().flex().items_center().whitespace_nowrap()
                .map(|made| if is_raised { made.left_0().pr(unit(14.0)) } else { made.right_0().pl(unit(14.0)) })
                .sized(&theme, Size::S).text_color(theme.colors.text).child(measure).child(text.clone()),
        );
    let icon = div()
        .id("hint")
        .role(Role::Note)
        .aria_label(text)
        .track_focus(&handle.tab_index(0).tab_stop(lively(cx)))
        .occlude()
        .flex_none()
        .h_full()
        .w(unit(CAPSULE - 3.0))
        .flex()
        .items_center()
        .justify_center()
        .on_hover(move |over, _, cx| {
            let over = *over;
            hovered.update(cx, |state, cx| {
                state.over = over;
                cx.notify();
            });
        })
        .child(Icon::new("info").size(Size::M).paint(if shown > 0.5 { Tone::Plain } else { Tone::Dim }));
    capsule(&theme)
        .flex()
        .overflow_hidden()
        .ring_when(ringed, &theme)
        .map(|made| if is_raised {
            made.left(unit(GAP)).bottom(unit(HIGH + APART)).child(icon).child(said)
        } else {
            made.right(unit(whole - edge + APART)).bottom(unit((HIGH - CAPSULE) * 0.5)).child(said).child(icon)
        })
}

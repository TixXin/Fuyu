use gpui::{AnyElement, App, InteractiveElement, IntoElement, ParentElement, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px, transparent_black};

use super::stuck::{SHOULDER, stuck};
use crate::{control::{Lettered, by_keyboard}, icon::Icon, popup::{notify_later, watch_bounds}, theme::{Size, Theme, Tone, lively, unit}, tween::Tween};

pub(super) const HIGH: f32 = 34.0;
pub(super) const GAP: f32 = 12.0;
const BESIDE: f32 = 8.0;
const BACK: f32 = 100.0;
const ROUND: f32 = 20.0;
const ROUND_ABOVE: f32 = 16.0;

pub(super) type OnFoot = Box<dyn FnOnce(f32, &mut Window, &mut App) -> AnyElement>;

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
    pub(super) back: Option<AnyElement>,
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
        let side = match (&back, &hint) {
            (Some(_), _) => BACK + SHOULDER * 2.0 + BESIDE,
            (None, Some(_)) => HIGH + SHOULDER * 2.0 + BESIDE,
            (None, None) => 0.0,
        };
        let room = f32::from(wide) / one - GAP * 2.0 - side * 2.0;
        let ground = theme.thin(theme.colors.base, 0.92);
        let foot = foot.map(|draw| stuck(draw(room, window, cx), ROUND, ground));
        let above = above.map(|child| stuck(div().pt(unit(2.0)).px(unit(2.0)).child(child), ROUND_ABOVE, ground));
        let hint = hint.map(|hint| {
            div().absolute().left(unit(GAP + SHOULDER)).bottom_0().child(stuck(unfolding(hint, window, cx), ROUND_ABOVE, ground))
        });
        let back = back.map(|back| {
            div().absolute().right(unit(GAP + SHOULDER)).bottom_0().child(stuck(div().h(unit(HIGH)).flex().items_center().px(unit(4.0)).child(back), ROUND_ABOVE, ground))
        });
        div()
            .absolute()
            .inset_0()
            .child(
                div().absolute().bottom_0().left(unit(GAP)).right(unit(GAP)).flex().items_end()
                    .child(div().flex_1().min_w(unit(side)))
                    .child(div().flex_none().flex().flex_col().items_center().children(above).children(foot))
                    .child(div().flex_1().min_w(unit(side))),
            )
            .children(hint)
            .children(back)
    }
}

fn unfolding(Hint { text, held }: Hint, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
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
    let said = div()
        .h_full()
        .w(words * shown)
        .flex_none()
        .relative()
        .overflow_hidden()
        .opacity(shown)
        .child(
            div().absolute().left_0().top_0().h_full().flex().items_center().pr(unit(14.0)).whitespace_nowrap()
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
        .w(unit(HIGH - 3.0))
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
    div()
        .h(unit(HIGH))
        .flex()
        .rounded_full()
        .overflow_hidden()
        .border(unit(1.5))
        .border_color(if ringed { theme.colors.focus } else { transparent_black() })
        .child(icon)
        .child(said)
}

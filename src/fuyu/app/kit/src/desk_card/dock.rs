use gpui::{App, Bounds, FontWeight, Hsla, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, PathBuilder, Pixels, Point, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, black, canvas, div, linear_color_stop, linear_gradient, point, prelude::FluentBuilder, px, white};

use crate::{reach::Reached, control::{Choose, Lettered, Ring, Tip, by_keyboard, clipped, plain_key}, theme::{Size, Theme, lively, unit}, tween::Tween};

pub(super) const HIGH: f32 = 54.0;
const WIDE: f32 = 112.0;
const AROUND: f32 = 8.0;
const ROUND: f32 = 22.0;
const SHOULDER: f32 = 16.0;
const RIM: f32 = 1.2;
const WORDS_IN: f32 = 10.0;
pub(crate) const SHADE: f32 = 0.56;

#[derive(IntoElement)]
pub(super) struct Dock {
    pub(super) name: SharedString,
    pub(super) options: Vec<(SharedString, SharedString)>,
    pub(super) picked: SharedString,
    pub(super) on_pick: Option<Choose<SharedString>>,
}

fn trace(mut path: PathBuilder, at: Bounds<Pixels>, one: f32) -> PathBuilder {
    let (round, shoulder) = (px(ROUND * one), px(SHOULDER * one));
    let (left, right, top, low) = (at.left(), at.right(), at.top(), at.bottom());
    let bend = |path: &mut PathBuilder, by: Pixels, outward: bool, to: Point<Pixels>| path.arc_to(point(by, by), px(0.0), false, outward, to);
    path.move_to(point(left - shoulder, low));
    bend(&mut path, shoulder, false, point(left, low - shoulder));
    path.line_to(point(left, top + round));
    bend(&mut path, round, true, point(left + round, top));
    path.line_to(point(right - round, top));
    bend(&mut path, round, true, point(right, top + round));
    path.line_to(point(right, low - shoulder));
    bend(&mut path, shoulder, false, point(right + shoulder, low));
    path
}

fn glass() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |at: Bounds<Pixels>, (), window, _| {
            let one = f32::from(window.rem_size()) / 16.0;
            let mut whole = trace(PathBuilder::fill(), at, one);
            whole.close();
            if let Ok(path) = whole.build() {
                window.paint_path(path, black().opacity(SHADE));
            }
            if let Ok(path) = trace(PathBuilder::stroke(px(RIM * one)), at, one).build() {
                window.paint_path(path, linear_gradient(180.0, linear_color_stop(white().opacity(0.55), 0.0), linear_color_stop(white().opacity(0.18), 1.0)));
            }
        },
    )
    .absolute()
    .inset_0()
}

fn ink(share: f32) -> Hsla {
    white().blend(black().opacity(0.88 * share))
}

impl RenderOnce for Dock {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { name, options, picked, on_pick } = self;
        let theme = Theme::of(cx);
        let count = options.len() as f32;
        let at = options.iter().position(|(id, _)| *id == picked).unwrap_or(0);
        let state = window.use_keyed_state("dock", cx, |_, cx| (Tween::new(at as f32), cx.focus_handle()));
        state.update(cx, |state, cx| state.0.aim(at as f32, cx));
        let (slid, handle) = (state.read(cx).0.now(window, cx), state.read(cx).1.clone());
        let ringed = by_keyboard(&handle, window);
        let pill = div()
            .absolute()
            .top(unit(AROUND))
            .left(unit(AROUND + WIDE * slid))
            .w(unit(WIDE))
            .h(unit(HIGH - AROUND * 2.0))
            .rounded_full()
            .bg(white().opacity(0.96))
            .ring_when(ringed, &theme);
        let ids: Vec<_> = options.iter().map(|(id, _)| id.clone()).collect();
        let by_key = on_pick.clone();
        let made = options.into_iter().enumerate().map(|(index, (id, label))| {
            let share = (1.0 - (slid - index as f32).abs()).clamp(0.0, 1.0);
            let pick = on_pick.clone();
            let (words, tip) = clipped(id.clone(), label.clone(), window, cx);
            div()
                .id(id.clone())
                .role(Role::Tab)
                .aria_label(label)
                .aria_selected(index == at)
                .w(unit(WIDE))
                .h_full()
                .px(unit(WORDS_IN))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .font_weight(FontWeight::SEMIBOLD)
                .sized(&theme, Size::M)
                .text_color(ink(share))
                .when_some(pick, |made, pick| made.on_activate(move |_, window, cx| pick(id.clone(), window, cx)))
                .tip(tip, &theme)
                .child(words)
        }).collect::<Vec<_>>();
        let bar = div()
            .id("dock")
            .role(Role::TabList)
            .aria_label(name)
            .track_focus(&handle.tab_index(0).tab_stop(lively(cx)))
            .occlude()
            .relative()
            .w(unit(WIDE * count + AROUND * 2.0))
            .h(unit(HIGH))
            .p(unit(AROUND))
            .flex()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let to = match plain_key(event) {
                    Some("left") => at.checked_sub(1),
                    Some("right") => Some(at + 1),
                    _ => return,
                };
                cx.stop_propagation();
                if let (Some(id), Some(pick)) = (to.and_then(|to| ids.get(to)), &by_key) {
                    pick(id.clone(), window, cx);
                }
            })
            .child(glass())
            .child(pill)
            .children(made);
        div().absolute().bottom_0().left_0().w_full().flex().justify_center().child(bar)
    }
}

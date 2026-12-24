use std::rc::Rc;

use gpui::{Anchor, Anchored, AnyElement, App, Bounds, BoxShadow, Deferred, InteractiveElement, IntoElement, ParentElement, Pixels, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, anchored, canvas, deferred, div, point, prelude::FluentBuilder, px};

use crate::{control::{Choose, Lettered, Opt, frame}, icon::Icon, theme::{Radius, Scope, Size, Theme, Tone, scope, unit}};

const EDGE: f32 = 8.0;
const TALLEST: f32 = 280.0;

pub(crate) fn watch_bounds(tell: impl FnOnce(Bounds<Pixels>, &mut App) + 'static) -> impl IntoElement {
    canvas(move |bounds, _, cx| tell(bounds, cx), |_, (), _, _| {}).absolute().top_0().left_0().size_full()
}

pub(crate) fn room(target: Bounds<Pixels>, window: &Window) -> Pixels {
    let whole = window.viewport_size().height;
    let below = whole - target.bottom() - px(EDGE + 4.0);
    let above = target.top() - px(EDGE + 4.0);
    below.max(above).min(px(TALLEST) * (window.rem_size() / px(16.0))).max(px(48.0))
}

pub(crate) fn popup(theme: &Rc<Theme>, target: Bounds<Pixels>, child: impl IntoElement) -> Deferred {
    let shell = frame(theme)
        .occlude()
        .min_w(target.size.width)
        .max_w(unit(360.0))
        .rounded(theme.radius(Radius::Medium))
        .bg(theme.colors.popup)
        .border_1()
        .border_color(theme.colors.line_strong)
        .shadow(vec![BoxShadow { color: theme.colors.shadow, offset: point(px(0.0), px(6.0)), blur_radius: px(18.0), spread_radius: px(0.0), inset: false }])
        .overflow_hidden()
        .child(child);
    let place: Anchored = anchored().anchor(Anchor::TopLeft).attach(target, Anchor::BottomLeft).offset(point(px(0.0), px(4.0))).snap_to_window_with_margin(px(EDGE));
    let whole: Scope = scope(Rc::clone(theme), place.child(shell));
    deferred(whole).with_priority(10)
}

pub(crate) struct Options {
    pub shown: Vec<Opt>,
    pub picked: SharedString,
    pub at: usize,
    pub scroll: ScrollHandle,
    pub tallest: Pixels,
    pub on_pick: Choose<usize>,
    pub on_point: Choose<usize>,
}

pub(crate) fn options(theme: &Theme, given: Options) -> AnyElement {
    let colors = theme.colors;
    let count = given.shown.len();
    let mut group = SharedString::default();
    let rows = given.shown.into_iter().enumerate().map(|(at, opt)| {
        let picked = opt.id == given.picked;
        let here = at == given.at;
        let heading = (!opt.group.is_empty() && opt.group != group).then(|| {
            group = opt.group.clone();
            div().px(theme.space(Size::M)).pt(theme.space(Size::S)).pb(unit(2.0)).sized(theme, Size::Xs).text_color(colors.faint).child(opt.group.clone())
        });
        let (pick, over) = (Rc::clone(&given.on_pick), Rc::clone(&given.on_point));
        div().flex().flex_col().children(heading).child(
            div()
                .id(("option", at))
                .role(Role::ListBoxOption)
                .aria_label(opt.label.clone())
                .aria_selected(picked)
                .aria_position_in_set(at + 1)
                .aria_size_of_set(count)
                .when(!opt.hint.is_empty(), |made| made.aria_description(opt.hint.clone()))
                .when(here, |made| made.aria_active_descendant().bg(colors.press))
                .flex()
                .items_center()
                .gap(theme.space(Size::M))
                .px(theme.space(Size::M))
                .py(unit(5.0))
                .rounded(theme.radius(Radius::Small))
                .cursor_pointer()
                .children(opt.icon.map(|icon| Icon::new(icon).size(Size::S)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().child(opt.label))
                        .when(!opt.hint.is_empty(), |made| made.child(div().sized(theme, Size::Xs).text_color(colors.dim).child(opt.hint))),
                )
                .child(div().w(theme.icon_size(Size::S)).flex_none().when(picked, |made| made.child(Icon::new("check").size(Size::S).paint(Tone::Accent))))
                .on_mouse_move(move |_, window, cx| over(at, window, cx))
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    pick(at, window, cx);
                }),
        )
    });
    div()
        .id("options")
        .role(Role::ListBox)
        .aria_size_of_set(count)
        .p(unit(4.0))
        .max_h(given.tallest)
        .overflow_y_scroll()
        .track_scroll(&given.scroll)
        .children(rows)
        .into_any_element()
}

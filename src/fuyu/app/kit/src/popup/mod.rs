use std::rc::Rc;

use gpui::{Anchor, Anchored, AnyElement, App, Bounds, BoxShadow, Context, Deferred, Div, Edges, FocusHandle, InteractiveElement, IntoElement, ParentElement, Pixels, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, anchored, canvas, deferred, div, point, prelude::FluentBuilder, px};

use crate::{control::{Choose, Lettered, Opt, Outlined, frame}, icon::Icon, shortcut::on_floor, theme::{Radius, Size, Theme, Tone, area, layer, pressed_layer, scope, unit}};

const EDGE: f32 = 8.0;
const TALLEST: f32 = 280.0;

pub(crate) fn watch_bounds(tell: impl FnOnce(Bounds<Pixels>, &mut App) + 'static) -> impl IntoElement {
    canvas(move |bounds, _, cx| tell(bounds, cx), |_, (), _, _| {}).absolute().top_0().left_0().size_full()
}

pub(crate) fn notify_later<T: 'static>(cx: &mut Context<T>) {
    let this = cx.entity().downgrade();
    cx.defer(move |cx| {
        let _ = this.update(cx, |_, cx| cx.notify());
    });
}

pub(crate) fn watch_width(tell: impl FnOnce(Pixels, &Window, &mut App) + 'static) -> impl IntoElement {
    canvas(move |bounds, window, cx| tell(bounds.size.width, window, cx), |_, (), _, _| {}).absolute().top_0().left_0().size_full()
}

fn below(target: Bounds<Pixels>, area: Bounds<Pixels>, scale: f32) -> (bool, Pixels) {
    let gap = px(EDGE + 4.0);
    let (under, over) = (area.bottom() - target.bottom() - gap, target.top() - area.top() - gap);
    let most = px(TALLEST) * scale;
    let below = under >= over || under >= most;
    (below, if below { under } else { over }.min(most).max(px(48.0)))
}

pub(crate) fn room(target: Bounds<Pixels>, window: &Window, cx: &App) -> Pixels {
    below(target, area(window, cx), window.rem_size() / px(16.0)).1
}

pub(crate) fn height(window: &Window, cx: &App) -> Pixels {
    (area(window, cx).size.height - px(EDGE * 2.0)).max(px(48.0))
}

pub(crate) fn margins(window: &Window, cx: &App) -> Edges<Pixels> {
    let (area, whole) = (area(window, cx), window.viewport_size());
    Edges { top: area.top() + px(EDGE), left: area.left() + px(EDGE), right: whole.width - area.right() + px(EDGE), bottom: whole.height - area.bottom() + px(EDGE) }
}

pub(crate) fn give_back(handle: FocusHandle, window: &mut Window, cx: &mut App) {
    window.focus(&handle, cx);
    window.defer(cx, move |window, cx| {
        if on_floor(window, cx) {
            window.focus(&handle, cx);
        }
    });
}

pub(crate) fn sheet(theme: &Theme) -> Div {
    frame(theme)
        .occlude()
        .rounded(theme.radius(Radius::Medium))
        .bg(theme.colors.popup)
        .border_1()
        .border_color(theme.colors.line_strong)
        .shadow(vec![BoxShadow { color: theme.colors.shadow, offset: point(px(0.0), px(6.0)), blur_radius: px(18.0), spread_radius: px(0.0), inset: false }])
        .overflow_hidden()
}

pub(crate) fn raise(theme: &Rc<Theme>, place: Anchored, shell: Div, cx: &App) -> Deferred {
    let (pressed, mine) = (pressed_layer(cx), layer(cx) + 1);
    let marked = shell.capture_any_mouse_down(move |_, _, _| pressed.set(pressed.get().max(mine)));
    deferred(scope(Rc::clone(theme), place.child(marked)).raised()).with_priority(9 + mine as usize)
}

pub(crate) fn popup(theme: &Rc<Theme>, target: Bounds<Pixels>, widest: f32, child: impl IntoElement, window: &Window, cx: &App) -> Deferred {
    let (below, _) = below(target, area(window, cx), window.rem_size() / px(16.0));
    let shell = sheet(theme).min_w(target.size.width.min(unit(widest).to_pixels(window.rem_size()))).max_w(unit(widest)).child(child);
    let place: Anchored = if below { anchored().anchor(Anchor::TopLeft).attach(target, Anchor::BottomLeft).offset(point(px(0.0), px(4.0))) } else { anchored().anchor(Anchor::BottomLeft).attach(target, Anchor::TopLeft).offset(point(px(0.0), px(-4.0))) };
    raise(theme, place.snap_to_window_with_margin(margins(window, cx)), shell, cx)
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
                .chosen(here, theme)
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

#[cfg(test)]
mod tests;

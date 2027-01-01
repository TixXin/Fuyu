mod clearing;
mod mirror;
mod within;

use std::rc::Rc;

use gpui::{AnyElement, App, Bounds, BoxShadow, Context, Deferred, Div, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement, Pixels, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, canvas, deferred, div, point, prelude::FluentBuilder, px, transparent_black};

use crate::{glass, glint::{Light, glint}, reach::Reached, control::{Choose, Cut, Lettered, Opt, Outlined, frame}, icon::Icon, shortcut::on_floor, theme::{Radius, Size, Theme, Tone, area, glassy, layer, pressed_layer, scope, unit}};

pub(crate) use mirror::{Drawn, Mirror, mirror};
pub(crate) use within::placed;
use clearing::clearing;
use within::within;

const EDGE: f32 = 8.0;
const CORNER: f32 = 5.0;
const TALLEST: f32 = 280.0;
const TALLEST_MENU: f32 = 480.0;

pub(crate) fn watch_bounds(tell: impl FnOnce(Bounds<Pixels>, &mut App) + 'static) -> impl IntoElement {
    canvas(move |bounds, _, cx| tell(bounds, cx), |_, (), _, _| {}).absolute().top_0().left_0().size_full()
}

fn mirror_follows(mirror: Entity<Mirror>) -> impl IntoElement {
    canvas(move |bounds, window, cx| Mirror::follow(&mirror, bounds, window, cx), |_, (), _, _| {}).absolute().top_0().left_0().size_full()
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

fn sides(target: Bounds<Pixels>, area: Bounds<Pixels>) -> (Pixels, Pixels) {
    let gap = px(EDGE + 4.0);
    (area.bottom() - target.bottom() - gap, target.top() - area.top() - gap)
}

fn below(target: Bounds<Pixels>, area: Bounds<Pixels>, scale: f32) -> (bool, Pixels) {
    let (under, over) = sides(target, area);
    let most = px(TALLEST) * scale;
    let below = under >= over || under >= most;
    (below, if below { under } else { over }.min(most).max(px(48.0)).min(within::available(area).height))
}

pub(crate) fn room(target: Bounds<Pixels>, window: &Window, cx: &App) -> Pixels {
    below(target, area(window, cx), window.rem_size() / px(16.0)).1
}

pub(crate) fn inner_width(window: &Window, cx: &App) -> Pixels {
    (within::available(area(window, cx)).width - px(2.0)).max(px(0.0))
}

pub(crate) fn menu_room(target: Bounds<Pixels>, window: &Window, cx: &App) -> Pixels {
    let (area, scale) = (area(window, cx), window.rem_size() / px(16.0));
    let (under, over) = sides(target, area);
    let there = if below(target, area, scale).0 { under } else { over };
    there.min(px(TALLEST_MENU) * scale).max(px(48.0))
}

pub(crate) fn height(window: &Window, cx: &App) -> Pixels {
    within::available(area(window, cx)).height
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
    paper(theme).occlude()
}

fn lifted(theme: &Theme) -> BoxShadow {
    BoxShadow { color: theme.colors.shadow, offset: point(px(0.0), px(6.0)), blur_radius: px(18.0), spread_radius: px(0.0), inset: false }
}

pub(crate) fn paper(theme: &Theme) -> Div {
    frame(theme)
        .rounded(theme.around(Radius::Small, unit(CORNER)))
        .bg(theme.colors.popup)
        .border_1()
        .border_color(theme.colors.line_strong)
        .shadow(vec![lifted(theme)])
        .overflow_hidden()
}

fn glazed(theme: &Theme, sheet: Div, cx: &App) -> Div {
    if !glassy(cx) || theme.contrast {
        return sheet;
    }
    let radius = theme.around(Radius::Small, unit(CORNER));
    let under = div().absolute().top_0().left_0().size_full().rounded(radius).shadow(vec![lifted(theme)]);
    div().relative().child(under).child(clearing(radius, theme)).child(sheet.rounded(radius).border_color(transparent_black()).bg(glass::sheet(theme)).shadow(Vec::new())).child(glint(radius, Light::slab(theme)))
}

pub(crate) fn raise(theme: &Rc<Theme>, place: impl ParentElement + IntoElement, shell: Div, cx: &App) -> Deferred {
    let (pressed, mine) = (pressed_layer(cx), layer(cx) + 1);
    let marked = shell.capture_any_mouse_down(move |_, _, _| pressed.set(pressed.get().max(mine)));
    deferred(scope(Rc::clone(theme), place.child(marked)).track_popups(crate::theme::popups(cx)).raised()).with_priority(9 + mine as usize)
}

pub(crate) fn popup(theme: &Rc<Theme>, target: Bounds<Pixels>, widest: f32, child: impl IntoElement, window: &Window, cx: &App) -> Deferred {
    popup_in(theme, target, widest, child, None, window, cx)
}

pub(crate) fn popup_in(theme: &Rc<Theme>, target: Bounds<Pixels>, widest: f32, child: impl IntoElement, mirror: Option<Entity<Mirror>>, window: &Window, cx: &App) -> Deferred {
    let area = area(window, cx);
    let (below, _) = below(target, area, window.rem_size() / px(16.0));
    let available = within::available(area);
    let width = unit(widest).to_pixels(window.rem_size()).clamp(px(0.0), available.width);
    let shell = sheet(theme).min_w(target.size.width.min(width)).max_w(width).max_h(available.height).child(child);
    let shell = match mirror {
        Some(mirror) => div().relative().child(mirror_follows(mirror)).child(shell.opacity(0.0)),
        None => glazed(theme, shell, cx),
    };
    raise(theme, within(target, area, below), shell, cx)
}

pub(crate) fn beside(theme: &Rc<Theme>, target: Bounds<Pixels>, below: bool, child: impl IntoElement, window: &Window, cx: &App) -> Deferred {
    let shell = glazed(theme, paper(theme).child(child), cx);
    let placed = within(target, area(window, cx), below).child(shell);
    deferred(scope(Rc::clone(theme), placed).raised()).with_priority(10 + layer(cx) as usize)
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
                        .child(div().cut().child(opt.label))
                        .when(!opt.hint.is_empty(), |made| made.child(div().sized(theme, Size::Xs).text_color(colors.dim).child(opt.hint))),
                )
                .child(div().w(theme.icon_size(Size::S)).flex_none().when(picked, |made| made.child(Icon::new("check").size(Size::S).paint(Tone::Accent))))
                .on_mouse_move(move |_, window, cx| over(at, window, cx))
                .on_activate(move |_, window, cx| {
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
        .max_h(given.tallest.max(px(0.0)))
        .overflow_y_scroll()
        .track_scroll(&given.scroll)
        .children(rows)
        .into_any_element()
}

#[cfg(test)]
mod tests;

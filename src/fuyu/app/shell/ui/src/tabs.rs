use app_kit::{Radius, Size, Theme, Tone, icon::Icon, unit};
use gpui::{
    AnimationExt, AnyElement, AppContext, Context, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, SpringAnimation, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, transparent_black,
};

use crate::{host::PageEntry, island::Island, letters::lettered, words::Word};

const WIDTH: f32 = 34.0;
const HEIGHT: f32 = 26.0;
const GAP: f32 = 2.0;

struct Name(SharedString);

impl Render for Name {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        lettered(&theme)
            .text_size(theme.text_size(Size::S))
            .line_height(theme.line_height(Size::S))
            .max_w(unit(280.0))
            .px(theme.space(Size::M))
            .py(theme.space(Size::Xs))
            .rounded(theme.radius(Radius::Small))
            .bg(theme.colors.popup)
            .border_1()
            .border_color(theme.colors.line)
            .child(self.0.clone())
    }
}

fn tab(
    page: &PageEntry,
    active: bool,
    (at, count): (usize, usize),
    theme: &Theme,
    cx: &mut Context<Island>,
) -> AnyElement {
    let (key, name) = (page.key.clone(), page.title.clone());
    let (hover, focus) = (theme.colors.hover, theme.colors.focus);
    let paint = if active { Tone::Accent } else { Tone::Dim };
    div()
        .id(page.key.clone())
        .role(Role::Tab)
        .aria_label(page.title.clone())
        .aria_selected(active)
        .aria_position_in_set(at + 1)
        .aria_size_of_set(count)
        .focusable()
        .tab_stop(true)
        .border_1()
        .border_color(transparent_black())
        .focus_visible(move |style| style.border_color(focus))
        .w(unit(WIDTH))
        .h(unit(HEIGHT))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .child(Icon::new(page.icon.clone()).size(Size::M).paint(paint))
        .when(!active, |made| made.hover(move |style| style.bg(hover)))
        .tooltip_show_delay(theme.motion.tooltip)
        .tooltip(move |_, cx| cx.new(|_| Name(name.clone())).into())
        .on_click(cx.listener(move |island, _, window, cx| {
            cx.stop_propagation();
            island.go(&key, window, cx);
        }))
        .into_any_element()
}

pub fn tabs(
    pages: &[&PageEntry],
    active: Option<&PageEntry>,
    theme: &Theme,
    cx: &mut Context<Island>,
) -> AnyElement {
    let at = active.and_then(|active| pages.iter().position(|page| page.key == active.key));
    let pill = at.map(|at| {
        let slide = SpringAnimation::new(theme.motion.glide()).to(at as f32);
        div()
            .absolute()
            .top_0()
            .w(unit(WIDTH))
            .h(unit(HEIGHT))
            .rounded_full()
            .bg(theme.colors.press)
            .with_spring("pill", slide, |pill, at| {
                pill.left(unit((WIDTH + GAP) * at))
            })
    });
    div()
        .id("tabs")
        .role(Role::TabList)
        .aria_label(Word::Pages.shared(theme.lang))
        .relative()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .items_center()
        .gap(unit(GAP))
        .children(pill)
        .children(pages.iter().enumerate().map(|(place, page)| {
            let set = (place, pages.len());
            tab(page, Some(place) == at, set, theme, cx)
        }))
        .into_any_element()
}

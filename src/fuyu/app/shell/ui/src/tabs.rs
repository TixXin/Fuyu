use std::collections::HashMap;

use app_kit::{
    Lang, Radius, Size, Theme, Tone,
    context_menu::{MenuButton, MenuGroup, MenuItem, MenuSpec},
    icon::Icon,
    lively, unit,
};
use app_shell_core::pages::header::HeaderTabs;
use gpui::{
    AnimationExt, AnyElement, AppContext, Context, Div, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, SpringAnimation, StatefulInteractiveElement, Styled,
    Window, canvas, div, prelude::FluentBuilder, relative, transparent_black,
};

use crate::{host::PageEntry, island::Island, letters::lettered, words::{Word, named, same_title}};

const WIDTH: f32 = 34.0;
const HEIGHT: f32 = 26.0;
const GAP: f32 = 2.0;
const SLOT: f32 = WIDTH + GAP;

struct Tab<'a> {
    page: &'a PageEntry,
    hint: SharedString,
}

impl Tab<'_> {
    fn name(&self) -> SharedString {
        if self.hint.is_empty() {
            self.page.title.clone()
        } else {
            format!("{} · {}", self.page.title, self.hint).into()
        }
    }
}

fn named_tabs<'a>(pages: &[&'a PageEntry], lang: Lang) -> Vec<Tab<'a>> {
    let mut counts = HashMap::<&str, (usize, usize)>::new();
    for page in pages {
        counts.entry(&page.title).or_default().1 += 1;
    }
    pages.iter().map(|&page| {
        let (index, total) = counts.entry(&page.title).or_default();
        *index += 1;
        let hint = if *total > 1 {
            same_title(*index, *total, lang)
        } else {
            SharedString::default()
        };
        Tab { page, hint }
    }).collect()
}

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

fn slot(inside: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .child(inside)
}

fn tab(
    entry: &Tab<'_>,
    active: bool,
    (at, count): (usize, usize),
    theme: &Theme,
    cx: &mut Context<Island>,
) -> AnyElement {
    let page = entry.page;
    let (key, name) = (page.key.clone(), entry.name());
    let (hover, focus, over) = (
        theme.colors.hover,
        theme.colors.focus,
        theme.colors.edge_over,
    );
    let paint = if active { Tone::Accent } else { Tone::Dim };
    let watch = cx.weak_entity();
    let (measured, hovered, moved) = (key.clone(), key.clone(), key.clone());
    let bounds = canvas(move |bounds, _, cx| {
        drop(watch.update(cx, |island, _| island.tab_bounds(measured, bounds)));
    }, |_, (), _, _| {}).absolute().size_full();
    let tab = div()
        .id(page.key.clone())
        .role(Role::Tab)
        .aria_label(name.clone())
        .aria_selected(active)
        .aria_position_in_set(at + 1)
        .aria_size_of_set(count)
        .focusable()
        .tab_stop(lively(cx))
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
        .relative()
        .child(bounds)
        .on_hover(cx.listener(move |island, over: &bool, window, cx| {
            island.tab_hover(&hovered, *over, window, cx);
        }))
        .on_mouse_move(cx.listener(move |island, _, window, cx| {
            island.tab_hover(&moved, true, window, cx);
        }))
        .child(Icon::new(page.icon.clone()).size(Size::M).paint(paint))
        .when(!active, |made| {
            made.hover(move |style| style.bg(hover).border_color(over))
        })
        .tooltip_show_delay(theme.motion.tooltip)
        .tooltip(move |_, cx| cx.new(|_| Name(name.clone())).into())
        .on_click(cx.listener(move |island, _, window, cx| {
            cx.stop_propagation();
            island.go(&key, window, cx);
        }));
    slot(tab).w(unit(SLOT)).into_any_element()
}

fn others(pages: &[Tab<'_>], active: Option<usize>, theme: &Theme, cx: &Context<Island>) -> AnyElement {
    let items: Vec<_> = pages
        .iter()
        .enumerate()
        .map(|(at, tab)| {
            let page = tab.page;
            MenuItem::new(page.key.clone(), page.title.clone())
                .icon(page.icon.clone())
                .hint(tab.hint.clone())
                .checked(Some(at) == active)
        })
        .collect();
    let name = Word::MorePages.shared(theme.lang);
    let button_name = match active.and_then(|at| pages.get(at)) {
        Some(tab) => named(&name, &tab.name(), theme.lang),
        None => name.clone(),
    };
    let spec = MenuSpec {
        name,
        groups: vec![MenuGroup::new(items)],
        ..MenuSpec::default()
    };
    let island = cx.entity().downgrade();
    let button = MenuButton::new("more-pages", move |_, _| spec.clone())
        .name(button_name)
        .size(Size::S)
        .on_pick(move |key, window, cx| {
            drop(island.update(cx, |island, cx| island.go(&key, window, cx)));
        });
    slot(button)
        .w(unit(SLOT))
        .h(unit(HEIGHT))
        .into_any_element()
}

fn fitting(count: usize, room: f32) -> usize {
    let widths = vec![f64::from(SLOT); count];
    let tabs = HeaderTabs {
        available: f64::from(room),
        beside_title: 0,
        with_text: &widths,
        icons: &widths,
        title_with_text: 0.0,
        title_with_icons: 0.0,
        row_min: 0.0,
        more: f64::from(SLOT),
        gap: 0.0,
    };
    tabs.fit().visible
}

pub fn tabs(
    pages: &[&PageEntry],
    active: Option<&PageEntry>,
    room: f32,
    theme: &Theme,
    cx: &mut Context<Island>,
) -> AnyElement {
    let at = active.and_then(|active| pages.iter().position(|page| page.key == active.key));
    let entries = named_tabs(pages, theme.lang);
    let (seen, rest) = entries.split_at(fitting(entries.len(), room));
    let more = (!rest.is_empty()).then(|| {
        let active = at.and_then(|at| at.checked_sub(seen.len()));
        others(rest, active, theme, cx)
    });
    let slots = (seen.len() + usize::from(!rest.is_empty())) as f32;
    let pill = at.map(|at| {
        let slide = SpringAnimation::new(theme.motion.glide()).to(at.min(seen.len()) as f32);
        let pill = div()
            .w(unit(WIDTH))
            .h(unit(HEIGHT))
            .rounded_full()
            .bg(theme.colors.press)
            .border_1()
            .border_color(theme.colors.edge_on)
            .debug_selector(|| "pill".to_owned());
        slot(pill)
            .absolute()
            .top_0()
            .w(relative(1.0 / slots))
            .with_spring("pill", slide, move |pill, at| {
                pill.left(relative(at / slots))
            })
    });
    div()
        .id("tabs")
        .role(Role::TabList)
        .aria_label(Word::Pages.shared(theme.lang))
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .children(pill)
        .children(seen.iter().enumerate().map(|(place, page)| {
            let set = (place, pages.len());
            tab(page, Some(place) == at, set, theme, cx)
        }))
        .children(more)
        .into_any_element()
}

use std::{cell::Cell, rc::Rc};

use app_kit::{Lang, Size, Theme, button::Button, measuring, popover::Popover, unit};
use app_shell_core::pages::layout::{Dock, Sides};
use gpui::{
    AnyElement, App, AvailableSpace, Context, InteractiveElement, IntoElement, ParentElement, Pixels,
    SharedString, Styled, Window, canvas, div, point, prelude::FluentBuilder, px, size,
};

use super::Island;
use crate::{
    host::{HeaderEntry, Host},
    panel::{ActionPlace, BETWEEN, HeaderRow, camera_width, header_inset},
    tabs::first_slot_width,
    words::Word,
};

const MOST: usize = 4;

type Widths = [Option<f32>; MOST];

#[derive(Clone, PartialEq)]
struct Metrics {
    page: Option<SharedString>,
    rem: Pixels,
    scale: f32,
    font: f32,
    lang: Lang,
}

#[derive(Default)]
pub(super) struct Headers {
    entries: Vec<HeaderEntry>,
    seen: Vec<SharedString>,
    metrics: Option<Metrics>,
    widths: Widths,
    expanded: bool,
}

struct Plan {
    count: usize,
    tabs: f32,
    place: ActionPlace,
}

impl Island {
    pub fn set_headers(&mut self, headers: Vec<HeaderEntry>, cx: &mut Context<Self>) {
        if self.headers.entries != headers {
            self.headers.entries = headers;
            self.reset_headers();
        }
        self.report_headers(cx);
        cx.notify();
    }

    pub(super) fn copy_headers(&mut self, other: &Self) {
        if self.headers.entries != other.headers.entries {
            self.headers.entries.clone_from(&other.headers.entries);
            self.reset_headers();
        }
    }

    fn reset_headers(&mut self) {
        self.headers.metrics = None;
        self.headers.widths = [None; MOST];
        self.headers.expanded = false;
    }

    fn headers_here(&self) -> Vec<&HeaderEntry> {
        let entries = &self.headers.entries;
        let here = |entry: &&HeaderEntry| {
            let active = self.active_entry();
            active.is_some_and(|page| entry.pages.contains(&page.key))
        };
        let everywhere = entries.iter().filter(|entry| entry.pages.is_empty());
        let shown = entries.iter().filter(here).chain(everywhere);
        shown.collect()
    }

    pub(crate) fn empty_pages(&self) -> (Word, Option<Word>) {
        let book = self.book();
        let mut hidden = false;
        let mut wings = Sides::default();
        for page in book.pages.iter().filter(|page| page.enabled) {
            if book.layout.is_hidden(&page.id) {
                hidden = true;
                continue;
            }
            match book.layout.dock(&page.id, book.sides) {
                Dock::Top => return (Word::NoPages, None),
                Dock::Left => wings.left = true,
                Dock::Right => wings.right = true,
            }
        }
        let location = match (wings.left, wings.right) {
            (true, true) => Word::PagesBoth,
            (true, false) => Word::PagesLeft,
            (false, true) => Word::PagesRight,
            (false, false) if hidden => return (Word::PagesHidden, Some(Word::ShowPagesHint)),
            (false, false) => return (Word::NoPages, Some(Word::NoPagesHint)),
        };
        (location, hidden.then_some(Word::OtherPagesHidden))
    }

    pub(crate) fn ask_settings(&self, cx: &mut App) {
        self.host.settings_wanted(cx);
    }

    pub(crate) fn ask_fresh_settings(&self, cx: &mut App) {
        self.host.fresh_settings_wanted(cx);
    }

    fn header_metrics(&self, rem: Pixels, theme: &Theme) -> Metrics {
        Metrics {
            page: self.active_page().cloned(),
            rem,
            scale: self.panel_scale() as f32,
            font: theme.font_scale,
            lang: theme.lang,
        }
    }

    fn header_plan(&self, total: usize, metrics: &Metrics, theme: &Theme, widths: Widths) -> Plan {
        let size = self.panel_size();
        let scale = metrics.scale;
        let rem = metrics.rem * scale;
        let one = f32::from(unit(1.0).to_pixels(rem));
        let circle = f32::from(theme.control_height(Size::M).to_pixels(rem));
        let gap = BETWEEN * one;
        let [top_left, top_right, ..] = self.settings.panel_radii();
        let radius = (top_left.max(top_right) * f64::from(scale)) as f32;
        let radius = radius.min(size.height as f32 / 2.0).min(size.width as f32 / 2.0);
        let inset = header_inset(radius, circle, scale);
        let row = (size.width as f32 - 2.0 * inset).max(0.0);
        let fixed = 2.0 * circle + gap;
        let more = circle + gap;
        let book = self.book();
        let has_tabs = book.pages.iter().any(|page| page.in_header && book.is_shown(&page.id));
        let tab = if has_tabs { first_slot_width(theme) * one } else { 0.0 };
        let wing = self.lines.notch().map(|notch| (row - camera_width(notch)) / 2.0);
        let required = fixed + if total > 0 { more } else { 0.0 };
        let (place, available) = match wing {
            Some(side) if side >= required.max(tab) => (ActionPlace::ByControls, side - fixed),
            Some(side) if side >= fixed.max(tab + more) => (ActionPlace::ByTabs, side - tab),
            Some(_) => (ActionPlace::BelowCamera, row - tab - fixed),
            None => (ActionPlace::ByControls, row - tab - fixed),
        };
        let mut count = 0;
        let mut used = 0.0;
        for (at, width) in widths.iter().take(total).enumerate() {
            used += width.unwrap_or(circle) + gap;
            let reserve = if at + 1 < total { more } else { 0.0 };
            if used + reserve <= available {
                count = at + 1;
            }
        }
        let inline: f32 = widths[..count].iter().flatten().map(|width| width + gap).sum();
        let actions = inline + if count < total { more } else { 0.0 };
        let tabs = match (wing, place) {
            (Some(side), ActionPlace::ByControls) => side,
            (Some(side), ActionPlace::ByTabs) => side - actions,
            _ => row - fixed - actions,
        };
        Plan { count, tabs: tabs.max(0.0) / one, place }
    }

    pub(super) fn draw_headers(&self, window: &mut Window, cx: &mut Context<Self>) -> HeaderRow {
        let theme = Self::theme(cx);
        let entries = self.headers_here();
        let metrics = self.header_metrics(window.rem_size(), &theme);
        let current = self.headers.metrics.as_ref() == Some(&metrics);
        let widths = if current { self.headers.widths } else { [None; MOST] };
        let plan = self.header_plan(entries.len(), &metrics, &theme, widths);
        let measured = Rc::new(Cell::new(widths));
        let mut items: Vec<_> = entries[..plan.count]
            .iter()
            .copied()
            .cloned()
            .enumerate()
            .map(|(at, entry)| action(self.host.clone(), entry, at, measured.clone(), &theme))
            .collect();
        if entries.len() > plan.count {
            let extra = entries[plan.count..].iter().copied().cloned().collect();
            items.push(self.more_actions(extra, &metrics, &theme, cx));
        }
        if !entries.is_empty() {
            let owner = cx.weak_entity();
            let expanded = self.headers.expanded && plan.count < entries.len();
            let visible = if expanded { entries.len() } else { plan.count };
            let refresh = !current
                || (self.picture.is_none() && visible != self.headers.seen.len())
                || expanded != self.headers.expanded;
            cx.defer(move |cx| {
                let actual = measured.get();
                if !refresh && actual == widths {
                    return;
                }
                drop(owner.update(cx, |island, cx| {
                    if island.active_page() != metrics.page.as_ref() || !island.is_open() || island.is_hidden() {
                        return;
                    }
                    island.headers.metrics = Some(metrics);
                    island.headers.widths = actual;
                    island.report_headers(cx);
                    if !current || actual != widths {
                        cx.notify();
                    }
                }));
            });
        }
        HeaderRow { items, tabs: plan.tabs, place: plan.place }
    }

    fn more_actions(
        &self,
        extra: Vec<HeaderEntry>,
        metrics: &Metrics,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let name = Word::MoreHeaders.shared(theme.lang);
        let button = Button::icon_only("more-actions", "ellipsis", name.clone()).size(Size::S);
        let island = cx.weak_entity();
        let host = self.host.clone();
        let page = metrics.page.clone();
        Popover::button("extra-actions", button, move |window, cx| {
            let rows = extra.iter().map(|entry| {
                div().id(entry.key.clone()).flex_none().child(host.header(entry, window, cx))
            });
            div().flex().flex_col().gap(unit(4.0)).children(rows).into_any_element()
        })
        .name(name)
        .width(self.panel_size().width as f32 / metrics.scale)
        .open(self.headers.expanded)
        .on_open(move |open, _, cx| {
            drop(island.update(cx, |island, cx| {
                if island.active_page() == page.as_ref() {
                    island.headers.expanded = open && island.is_open();
                    island.report_headers(cx);
                    cx.notify();
                }
            }));
        })
        .into_any_element()
    }

    pub(super) fn drop_headers(&mut self, plugin: &str) {
        let before = self.headers.entries.len();
        self.headers.entries.retain(|entry| entry.plugin != plugin);
        if self.headers.entries.len() != before {
            self.reset_headers();
        }
    }

    pub(super) fn report_headers(&mut self, cx: &mut App) {
        if self.picture.is_some() {
            return;
        }
        self.report_center(cx);
        if self.headers.entries.is_empty() && self.headers.seen.is_empty() {
            return;
        }
        let theme = Self::theme(cx);
        let rem = self.headers.metrics.as_ref().map_or(px(16.0), |metrics| metrics.rem);
        let metrics = self.header_metrics(rem, &theme);
        if self.headers.metrics.as_ref() != Some(&metrics) {
            self.reset_headers();
            self.headers.metrics = Some(metrics.clone());
        }
        let showing = self.session.is_open() && !self.is_hidden();
        let entries = self.headers_here();
        let plan = self.header_plan(entries.len(), &metrics, &theme, self.headers.widths);
        let expanded = showing && self.headers.expanded && plan.count < entries.len();
        let count = if !showing { 0 } else if expanded { entries.len() } else { plan.count };
        let keys: Vec<_> = entries.into_iter().take(count).map(|entry| entry.key.clone()).collect();
        self.headers.expanded = expanded;
        if keys != self.headers.seen {
            self.host.headers_seen(&keys, cx);
            self.headers.seen = keys;
        }
    }
}

fn action(
    host: Rc<dyn Host>,
    entry: HeaderEntry,
    at: usize,
    measured: Rc<Cell<Widths>>,
    theme: &Theme,
) -> AnyElement {
    let known = measured.get()[at];
    let name = SharedString::from(format!("header {}", entry.key));
    let content = canvas(
        move |bounds, window, cx| {
            let layout = |window: &mut Window, cx: &mut App| {
                let mut child = host.header(&entry, window, cx);
                let space = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
                let size = child.layout_as_root(space, window, cx);
                (child, size)
            };
            let (mut child, size) = if known.is_some() {
                layout(window, cx)
            } else {
                measuring(window, cx, layout)
            };
            let width = f32::from(size.width);
            if width <= 0.0 || !width.is_finite() {
                return None;
            }
            let mut widths = measured.get();
            widths[at] = Some(width);
            measured.set(widths);
            if known.is_none() || size.width > bounds.size.width {
                return None;
            }
            let y = bounds.top() + (bounds.size.height - size.height) / 2.0;
            child.prepaint_at(point(bounds.left(), y), window, cx);
            Some(child)
        },
        |_, child, window, cx| {
            if let Some(mut child) = child {
                child.paint(window, cx);
            }
        },
    );
    div()
        .id(name)
        .flex_none()
        .overflow_hidden()
        .when(known.is_none(), |slot| slot.absolute())
        .w(px(known.unwrap_or_default()))
        .h(theme.control_height(Size::M))
        .child(content.size_full())
        .into_any_element()
}

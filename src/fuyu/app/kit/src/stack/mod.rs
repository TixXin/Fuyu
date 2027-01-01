mod dressed;

use std::rc::Rc;

pub use dressed::{Backdrop, Dressed};

use gpui::{AnimationExt, AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, RenderOnce, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, relative};
use gpui_base::{Scrollbar, ScrollbarMode};

use crate::{reach::Reached, control::{Choose, Cut, Edged, Lettered, Ring, Tip}, icon::Icon, popup::{notify_later, watch_bounds}, theme::{has_bars, lively, Radius, Size, Theme, Tone, unit}};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Stretch,
    Start,
    Center,
    End,
    Between,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    #[default]
    None,
    Card,
    Sunken,
}

#[derive(IntoElement)]
pub struct Stack {
    id: gpui::ElementId,
    across: bool,
    gap: Size,
    padded: Size,
    align: Align,
    fill: Fill,
    grow: bool,
    wrap: bool,
    scrolls: bool,
    narrow: f32,
    by: Option<ScrollHandle>,
    title: SharedString,
    open: Option<bool>,
    name: SharedString,
    tip: SharedString,
    children: Vec<AnyElement>,
    on_press: Option<Choose<()>>,
    on_open: Option<Choose<bool>>,
}

struct Kept {
    given: bool,
    open: bool,
    width: Pixels,
    scroll: ScrollHandle,
}

impl Stack {
    pub fn new(id: impl Into<gpui::ElementId>) -> Self {
        Self {
            id: id.into(),
            across: false,
            gap: Size::M,
            padded: Size::None,
            align: Align::Stretch,
            fill: Fill::None,
            grow: false,
            wrap: false,
            scrolls: false,
            narrow: 0.0,
            by: None,
            title: SharedString::default(),
            open: None,
            name: SharedString::default(),
            tip: SharedString::default(),
            children: Vec::new(),
            on_press: None,
            on_open: None,
        }
    }

    pub fn across(mut self) -> Self {
        self.across = true;
        self
    }

    pub fn gap(mut self, gap: Size) -> Self {
        self.gap = gap;
        self
    }

    pub fn padded(mut self, padded: Size) -> Self {
        self.padded = padded;
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    pub fn fill(mut self, fill: Fill) -> Self {
        self.fill = fill;
        self
    }

    pub fn grow(mut self, grow: bool) -> Self {
        self.grow = grow;
        self
    }

    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    pub fn scrolls(mut self, scrolls: bool) -> Self {
        self.scrolls = scrolls;
        self
    }

    pub fn scrolls_by(mut self, scroll: ScrollHandle) -> Self {
        self.scrolls = true;
        self.by = Some(scroll);
        self
    }

    pub fn narrow(mut self, below: f32) -> Self {
        self.narrow = below;
        self
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = title.into();
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = tip.into();
        self
    }

    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(move |(), window, cx| press(window, cx)));
        self
    }

    pub fn on_open(mut self, open: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(open));
        self
    }
}

impl ParentElement for Stack {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

pub(crate) fn bar(theme: &Theme, handle: &(impl gpui_base::ScrollbarHandle + Clone), cx: &App) -> gpui::Div {
    if !has_bars(cx) {
        return div().absolute().size_0();
    }
    let colors = theme.colors;
    let rest = if theme.contrast { colors.line_strong } else { colors.track };
    div().absolute().top_0().right_0().bottom_0().w(unit(10.0)).child(Scrollbar::vertical(handle).id("bar").mode(ScrollbarMode::Hover).styles(move |styles| {
        styles.thumb(move |thumb| thumb.bg(rest)).thumb_hover(move |thumb| thumb.bg(colors.faint)).thumb_active(move |thumb| thumb.bg(colors.faint))
    }))
}

impl RenderOnce for Stack {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let given = self.open.unwrap_or(true);
        let kept = window.use_keyed_state((self.id.clone(), "kept"), cx, |_, _| Kept { given, open: given, width: px(0.0), scroll: ScrollHandle::new() });
        let (open, width, scroll) = kept.update(cx, |kept, _| {
            if kept.given != given {
                kept.given = given;
                kept.open = given;
            }
            (kept.open, kept.width, self.by.clone().unwrap_or_else(|| kept.scroll.clone()))
        });
        let limit = self.narrow / 16.0 * f32::from(window.rem_size());
        let narrow = self.narrow > 0.0 && width > px(0.0) && f32::from(width) < limit;
        let across = self.across && !narrow;

        let body = div()
            .min_w_0()
            .w_full()
            .flex()
            .map(|made| if across { made.flex_row() } else { made.flex_col() })
            .when(self.wrap && across, |made| made.flex_wrap())
            .gap(theme.space(self.gap))
            .map(|made| match self.align {
                Align::Stretch if across => made.items_center(),
                Align::Stretch => made.items_stretch(),
                Align::Start => made.items_start(),
                Align::Center => made.items_center(),
                Align::End => made.items_end(),
                Align::Between => made.justify_between().when(across, |made| made.items_center()),
            })
            .children(self.children);
        let body = if self.scrolls {
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(div().id("scroll").size_full().overflow_y_scroll().track_scroll(&scroll).child(body))
                .child(bar(&theme, &scroll, cx))
                .into_any_element()
        } else {
            body.into_any_element()
        };

        let folds = self.open.is_some();
        let heading = (!self.title.is_empty()).then(|| {
            let line = div()
                .id("title")
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .gap(theme.space(Size::Xs))
                .rounded(theme.radius(Radius::Small))
                .sized(&theme, Size::S)
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.dim)
                .child(div().min_w_0().cut().child(self.title.clone()));
            if !folds {
                return line.role(Role::Heading).aria_label(self.title.clone());
            }
            let (kept, on_open) = (kept.clone(), self.on_open.clone());
            line.role(Role::Button)
                .aria_label(self.title.clone())
                .aria_expanded(open)
                .focusable()
                .tab_stop(lively(cx))
                .cursor_pointer()
                .ring(&theme)
                .hover(move |style| style.text_color(colors.text))
                .child(Icon::new(if open { "chevron-down" } else { "chevron-right" }).size(Size::Xs).paint(Tone::Dim))
                .on_activate(move |_, window, cx| {
                    cx.stop_propagation();
                    kept.update(cx, |kept, cx| {
                        kept.open = !open;
                        cx.notify();
                    });
                    if let Some(on_open) = &on_open {
                        on_open(!open, window, cx);
                    }
                })
        });
        let titled = heading.is_some();
        let body = if folds && titled {
            body_shown(body, open, &theme)
        } else {
            Some(body)
        };

        let watched = kept.clone();
        let named = !self.name.is_empty();
        div()
            .id(self.id)
            .relative()
            .min_w_0()
            .max_w(relative(1.0))
            .flex()
            .flex_col()
            .map(|made| if self.grow { made.flex_1() } else { made })
            .when(self.scrolls, |made| made.size_full())
            .when(titled, |made| made.gap(theme.space(Size::S)))
            .p(theme.space(self.padded))
            .map(|made| match self.fill {
                Fill::None => made,
                Fill::Card => made.bg(colors.card).rounded(theme.radius(Radius::Large)),
                Fill::Sunken => made.bg(colors.sunken).rounded(theme.radius(Radius::Large)),
            })
            .when(self.narrow > 0.0, |made| {
                made.w_full().child(watch_bounds(move |bounds, cx| {
                    watched.update(cx, |kept, cx| {
                        if kept.width != bounds.size.width {
                            kept.width = bounds.size.width;
                            notify_later(cx);
                        }
                    });
                }))
            })
            .children(heading)
            .children(body)
            .when(!self.tip.is_empty(), |made| made.aria_description(self.tip.clone()))
            .tip(self.tip, &theme)
            .when(named && self.on_press.is_none(), |made| made.role(Role::Group).aria_label(self.name.clone()))
            .when_some(self.on_press, |made, press| {
                made.role(Role::Button)
                    .aria_label(if named { self.name } else { self.title })
                    .focusable()
                    .tab_stop(lively(cx))
                    .cursor_pointer()
                    .rounded(theme.radius(Radius::Large))
                    .ring(&theme)
                    .hover(move |style| style.bg(colors.hover).edged(colors.edge_over))
                    .on_activate(move |_, window, cx| {
                        cx.stop_propagation();
                        press((), window, cx);
                    })
            })
    }
}

fn body_shown(body: AnyElement, open: bool, theme: &Theme) -> Option<AnyElement> {
    open.then(|| div().w_full().min_w_0().child(body).with_animation("unfold", theme.motion.enter(), |made, at| made.opacity(at)).into_any_element())
}

#[cfg(test)]
mod tests;

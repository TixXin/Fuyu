use std::rc::Rc;

use gpui::{App, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, transparent_black};

use crate::{control::{Choose, Cut, Lettered}, theme::{Size, Theme, lively, unit}, tween::Tween};

const WIDEST: f32 = 180.0;
const COMING: f32 = 8.0;
const FIRST: f32 = 60.0;
const ROOT: f32 = 46.0;
const PARENT: f32 = 84.0;

#[derive(IntoElement)]
pub struct Crumbs {
    id: ElementId,
    name: SharedString,
    crumbs: Vec<(SharedString, SharedString)>,
    on_pick: Option<Choose<SharedString>>,
}

impl Crumbs {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self { id: id.into(), name: name.into(), crumbs: Vec::new(), on_pick: None }
    }

    pub fn crumb(mut self, id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        self.crumbs.push((id.into(), label.into()));
        self
    }

    pub fn on_pick(mut self, pick: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(pick));
        self
    }
}

fn least(label: &str, at: usize) -> f32 {
    let words: f32 = label.chars().map(|letter| if letter.is_ascii() { 7.0 } else { 13.5 }).sum();
    (words + 11.0 + if at > 0 { 12.0 } else { 0.0 }).min(if at > 0 { PARENT } else { ROOT })
}

impl RenderOnce for Crumbs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, name, crumbs, on_pick } = self;
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let last = crumbs.len().saturating_sub(1);
        let made: Vec<_> = crumbs
            .into_iter()
            .enumerate()
            .map(|(at, (crumb, label))| {
                let key = SharedString::from(format!("{crumb}:{at}"));
                let came = window.use_keyed_state(ElementId::from((id.clone(), key)), cx, |_, cx| {
                    let mut came = Tween::new(0.0);
                    came.aim(1.0, cx);
                    came
                });
                let came = came.read(cx).now(window, cx);
                let slash = (at > 0).then(|| div().flex_none().px(unit(4.0)).text_color(colors.faint).child("/"));
                let shown = div()
                    .id((crumb.clone(), at))
                    .aria_label(label.clone())
                    .min_w_0()
                    .px(unit(5.0))
                    .py(unit(2.0))
                    .rounded(unit(6.0))
                    .border(px(1.5))
                    .border_color(transparent_black())
                    .cut();
                let shown = if at == last {
                    shown.role(Role::Heading).font_weight(FontWeight::SEMIBOLD).text_color(colors.text)
                } else {
                    let pick = on_pick.clone();
                    shown
                        .role(Role::Link)
                        .occlude()
                        .tab_index(0)
                        .tab_stop(lively(cx))
                        .focus_visible(move |style| style.border_color(colors.focus))
                        .max_w(unit(WIDEST))
                        .cursor_pointer()
                        .text_color(colors.dim)
                        .hover(move |style| style.bg(colors.hover).text_color(colors.text))
                        .when_some(pick, |made, pick| made.on_click(move |_, window, cx| pick(crumb.clone(), window, cx)))
                };
                div()
                    .relative()
                    .left(unit(COMING * (1.0 - came)))
                    .opacity(came)
                    .min_w(unit(if at < last { least(&label, at) } else { 0.0 }))
                    .when(at < last, |mut made| {
                        made.style().flex_shrink = Some(FIRST);
                        made
                    })
                    .flex()
                    .items_center()
                    .children(slash)
                    .child(shown.child(label))
            })
            .collect();
        div().id(id).role(Role::Navigation).aria_label(name).min_w_0().flex().items_center().sized(&theme, Size::M).children(made)
    }
}

#[cfg(test)]
mod tests;

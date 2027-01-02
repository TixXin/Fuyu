use std::rc::Rc;

use app_kit::{
    Lang, Radius, Size, Theme,
    button::{Button, ButtonStyle},
};
use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, px};

use super::Welcome;
use super::super::{Board, BoardDeed};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub key: SharedString,
    pub title: SharedString,
    pub maker: SharedString,
    pub left: usize,
}

impl Board {
    pub fn set_step(&mut self, step: Option<Step>, cx: &mut Context<Self>) {
        if self.step != step {
            self.step = step;
            self.settle(cx);
        }
    }

    pub fn shows_step(&self) -> bool {
        !self.is_editing
            && self.arrival.as_ref().is_some_and(|here| here.welcome == Welcome::Idle && here.inventory != super::Inventory::Loading)
    }

    pub fn step_width(&self) -> f32 {
        (self.room.width as f32 - 48.0).max(0.0)
    }

    pub(super) fn step_card(&self, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Option<(SharedString, AnyElement)> {
        let step = self.step.as_ref().filter(|_| self.shows_step())?;
        let zh = theme.lang == Lang::Zh;
        let from = if zh { format!("来自 {}", step.maker) } else { format!("From {}", step.maker) };
        let label = match (step.left > 1, zh) {
            (true, true) => "下一步",
            (true, false) => "Next",
            (false, true) => "完成",
            (false, false) => "Done",
        };
        let host = Rc::clone(&self.host);
        let key = step.key.clone();
        let inside = self.host.step(&step.key, window, cx);
        let done = Button::new("welcome-step-done", label)
            .size(Size::S)
            .style(ButtonStyle::Primary)
            .on_press(move |_, cx| host.told(BoardDeed::StepDone { key: key.clone() }, cx));
        let body = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(theme.space(Size::S))
            .rounded(theme.radius(Radius::Large))
            .border_1()
            .border_color(theme.colors.line)
            .p(theme.space(Size::M))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(step.title.clone()))
            .child(div().text_color(theme.colors.dim).child(SharedString::from(from)))
            .child(div().w_full().max_h(px(360.0)).overflow_hidden().child(inside))
            .child(div().flex().child(done));
        Some((step.title.clone(), body.into_any_element()))
    }
}

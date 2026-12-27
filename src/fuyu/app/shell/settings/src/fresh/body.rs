use app_kit::{
    Lang, Size, Theme,
    empty::{Empty, EmptyKind},
    form::{FormEvent, FormSpec},
    side_shell::SideShell,
    unit,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, Window, div,
};

use super::{FreshSettings, pages};
use crate::pages::{GENERAL, LOOK};

const FORM_WIDTH: f32 = 880.0;

impl FreshSettings {
    pub(super) fn body_spec(&self, lang: Lang) -> Option<FormSpec> {
        let sections = match self.at.as_ref() {
            GENERAL => self.general.sections(&self.known, lang),
            LOOK => self.appearance.sections(&self.known.look, lang),
            _ => return None,
        };
        Some(FormSpec {
            name: pages::title(&self.at, &self.known.facts.cards, lang, &self.panels.layout),
            sections,
            search: false,
        })
    }

    pub(super) fn body_event(&mut self, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.loaded && self.at == GENERAL {
            self.general_event(event, window, cx);
        } else if self.loaded && self.at == LOOK {
            self.appearance_event(event, window, cx);
        }
    }

    pub(super) fn body(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        if self.bare {
            return div().into_any_element();
        }
        let mut column = div().w_full().max_w(unit(FORM_WIDTH)).flex().flex_col().gap(theme.space(Size::L));
        let mut latest = None;
        if self.loaded {
            column = column.child(self.form.clone());
            if self.at == GENERAL {
                let mut notices = self.general_feedback(theme, cx);
                latest = notices.pop();
                column = column.children(notices);
            } else if self.at == LOOK {
                let mut feedback = self.appearance.feedback(&self.known.look, theme, cx);
                latest = feedback.pop();
                column = column.children(feedback);
            }
        } else {
            column = column.child(Empty::new("loading", EmptyKind::Loading, "").rows(3));
        }
        let bottom = if latest.is_some() { theme.space(Size::S) } else { unit(SideShell::INSET) };
        let scroll = div()
            .id("settings-body")
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div()
                    .px(unit(SideShell::INSET))
                    .pt(theme.space(Size::Xl))
                    .pb(bottom)
                    .child(column),
            );
        let feedback = latest.map(|notice| {
            div()
                .flex_none()
                .px(unit(SideShell::INSET))
                .py(theme.space(Size::M))
                .child(div().w_full().max_w(unit(FORM_WIDTH)).child(notice))
        });
        div().size_full().flex().flex_col().child(scroll).children(feedback).into_any_element()
    }
}

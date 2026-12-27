use std::rc::Rc;

use app_kit::{
    Lang, Size, Theme, Tone,
    empty::{Empty, EmptyKind},
    form::{FormEvent, FormSpec},
    side_shell::SideShell,
    text::Text,
    toggle::Toggle,
    unit,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement,
    Styled, Window, div,
};

use super::{FreshSettings, backup, pages};
use crate::pages::{GENERAL, LAYOUT, LOOK, MARKET, TROUBLE};

pub(super) const FORM_WIDTH: f32 = 880.0;

const AROUND_TOGGLE: f32 = 6.0;
pub(super) const TOP: f32 = 20.0;

pub(super) fn flush(toggle: Toggle) -> AnyElement {
    div().w_full().child(div().mx(unit(-AROUND_TOGGLE)).child(toggle)).into_any_element()
}

pub(super) fn headed(title: SharedString, card: impl IntoElement, theme: &Theme) -> AnyElement {
    div().w_full().flex().flex_col().gap(theme.space(Size::S))
        .child(div().id(title.clone()).role(Role::Heading).aria_label(title.clone()).px(theme.space(Size::Xs)).child(Text::plain("heading", title).size(Size::S).paint(Tone::Dim)))
        .child(card)
        .into_any_element()
}

impl FreshSettings {
    pub(super) fn body_spec(&self, lang: Lang) -> Option<FormSpec> {
        let sections = match self.at.as_ref() {
            GENERAL => self.general.sections(&self.known, lang),
            LOOK => self.appearance.sections(&self.known.look, lang),
            _ => return self.topic_spec(lang),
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
        } else if self.loaded {
            self.topic_event(event, window, cx);
        }
    }

    fn special(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        Some(match self.at.as_ref() {
            LOOK => self.themes(theme, window, cx),
            "panel" => self.to_tabs(theme, cx),
            MARKET => self.market_page(theme, cx),
            TROUBLE => self.trouble_page(theme, cx),
            backup::PAGE => self.backup_page(theme, cx),
            pages::ABOUT_ID => self.about_head(theme, cx),
            _ => return None,
        })
    }

    pub(super) fn body(&self, theme: &Rc<Theme>, window: &Window, cx: &Context<Self>) -> AnyElement {
        if self.at == LAYOUT {
            return self.places_page(theme, cx);
        }
        let special = self.loaded.then(|| self.special(theme, window, cx)).flatten();
        if self.bare && self.loaded && special.is_none() {
            return self.topic_empty(theme.lang, cx);
        }
        let mut column = div().w_full().max_w(unit(FORM_WIDTH)).mx_auto().flex().flex_col().gap(theme.space(Size::L));
        let mut latest = None;
        if self.loaded {
            let links = self.topic_links(theme, cx);
            column = if self.at == LOOK { column.children(special).children(links) } else { column.children(links).children(special) };
            if !self.bare {
                column = column.child(self.form.clone());
            }
            if self.at == pages::ABOUT_ID {
                column = column.child(self.about_links(theme.lang));
            }
            if self.at == GENERAL {
                let mut notices = self.general_feedback(theme, cx);
                latest = notices.pop();
                column = column.children(notices);
            } else if self.at == LOOK {
                let mut feedback = self.appearance.feedback(&self.known.look, theme, cx);
                latest = feedback.pop();
                column = column.children(feedback);
            } else {
                if self.at == super::open_apps::PAGE {
                    column = column.children(self.apps_card(theme, cx));
                }
                if self.at == crate::pages::SHORTCUTS && !self.form.read(cx).is_searching() {
                    column = column.child(self.keys_card(theme));
                }
                latest = self.topic_feedback(theme, cx);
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
                    .pt(unit(TOP))
                    .pb(bottom)
                    .child(column),
            );
        let feedback = latest.map(|notice| {
            div()
                .flex_none()
                .px(unit(SideShell::INSET))
                .py(theme.space(Size::M))
                .child(div().w_full().max_w(unit(FORM_WIDTH)).mx_auto().child(notice))
        });
        div().size_full().flex().flex_col().children(self.stage_strip(theme, window, cx)).child(scroll).children(feedback).into_any_element()
    }
}

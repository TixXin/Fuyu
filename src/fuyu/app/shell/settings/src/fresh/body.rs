use std::rc::Rc;

use app_kit::{
    Size, Theme, Tone,
    button::Button,
    empty::{Empty, EmptyKind},
    form::{Form, FormEvent, FormSpec},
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
use crate::pages::{GENERAL, LAYOUT, MARKET, TROUBLE};

pub(super) const FORM_WIDTH: f32 = 920.0;

const AROUND_TOGGLE: f32 = 6.0;
pub(super) const TOP: f32 = 20.0;

pub(super) fn flush(toggle: Toggle) -> AnyElement {
    div().w_full().child(div().mx(unit(-AROUND_TOGGLE)).child(toggle)).into_any_element()
}

pub(super) fn headed(title: SharedString, card: impl IntoElement, theme: &Theme) -> AnyElement {
    div().w_full().flex().flex_col().gap(theme.space(Size::S))
        .child(div().id(title.clone()).role(Role::Heading).aria_label(title.clone()).px(theme.space(Size::Xs)).child(Text::plain("heading", title).size(Size::S).bold(true)))
        .child(card)
        .into_any_element()
}

pub(super) fn docked(notice: AnyElement) -> AnyElement {
    div().flex_none().px(unit(SideShell::INSET)).py(unit(8.0)).child(div().w_full().max_w(unit(FORM_WIDTH)).mx_auto().child(notice)).into_any_element()
}

pub(super) fn said(id: &'static str, message: SharedString, undo: Option<Button>, theme: &Theme) -> AnyElement {
    if id == "topic-feedback" && undo.is_none() {
        return super::plugin_edit::topic_status(message, theme);
    }
    status(id, message, undo, theme)
}

pub(super) fn status(id: &'static str, message: SharedString, undo: Option<Button>, theme: &Theme) -> AnyElement {
    div().id(id).role(Role::Status).aria_label(message.clone()).w_full().flex().items_center().gap(theme.space(Size::S))
        .child(div().flex_1().min_w_0().child(Text::plain("result", message).size(Size::S).paint(Tone::Dim).lines(1)))
        .children(undo)
        .into_any_element()
}

impl FreshSettings {
    pub(super) fn body_spec(&self, theme: &Theme) -> Option<FormSpec> {
        let lang = theme.lang;
        let sections = match self.at.as_ref() {
            GENERAL => self.general.sections(&self.known, lang),
            page if pages::is_look(page) => {
                let mut sections = self.appearance.sections(&self.known.look.on(self.side_shown()), page, lang);
                if pages::is_tab(page) {
                    for section in &mut sections {
                        section.hint = SharedString::default();
                        section.fields.iter_mut().for_each(|field| field.help = SharedString::default());
                    }
                }
                sections
            }
            page if pages::is_size(page) => {
                let mut spec = self.topic_spec(theme)?;
                if self.stage.exact {
                    for field in spec.sections.iter_mut().flat_map(|s| &mut s.fields) {
                        if let app_kit::form::Control::Slider { limits, value, unit, .. } = &field.control {
                            field.title = format!("{} · {}", field.title, unit.trim()).into();
                            let mut limits = *limits;
                            limits.step = limits.step.min(1.0);
                            field.control = app_kit::form::Control::Number { limits, value: *value };
                        }
                    }
                }
                return Some(spec);
            }
            _ => return self.topic_spec(theme),
        };
        Some(FormSpec {
            name: pages::title(&self.at, &self.known.facts.cards, lang, &self.panels.layout),
            sections,
            search: false,
        })
    }

    pub(super) fn body_event(&mut self, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.page_heard(event);
        if self.loaded && self.at == GENERAL {
            self.general_event(event, window, cx);
        } else if self.loaded && pages::is_look(&self.at) {
            self.appearance_event(event, window, cx);
        } else if self.loaded {
            if pages::is_size(&self.at) && self.size_input(event, window, cx) {
                return;
            }
            self.topic_event(event, window, cx);
        }
    }

    fn special(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        Some(match self.at.as_ref() {
            MARKET => self.market_page(theme, cx),
            TROUBLE => self.trouble_page(theme, cx),
            backup::PAGE => self.backup_page(theme, cx),
            pages::ABOUT_ID => self.about_head(theme, cx),
            _ => return None,
        })
    }

    pub(super) fn body(&self, theme: &Rc<Theme>, cx: &Context<Self>) -> AnyElement {
        if self.at == LAYOUT {
            return self.places_page(theme, cx);
        }
        if pages::is_shortcut_area(&self.at) {
            return self.shortcuts_page(theme, cx);
        }
        let special = self.loaded.then(|| self.special(theme, cx)).flatten();
        if self.bare && self.loaded && special.is_none() {
            return self.topic_empty(theme.lang, cx);
        }
        let mut column = div().w_full().max_w(unit(FORM_WIDTH)).mx_auto().flex().flex_col().gap(theme.space(Size::L));
        let mut latest = None;
        if self.loaded {
            let links = self.topic_links(theme, cx);
            let (above, below) = if self.at == crate::pages::NOTICES { (None, links) } else { (links, None) };
            column = column.children(above).children(special);
            if !self.bare {
                column = column.child(Form::in_scroll(&self.form, &self.scroll));
            }
            column = column.children(below);
            if self.at == pages::ABOUT_ID {
                column = column.child(self.about_links(theme, cx));
            }
            if self.at == GENERAL {
                column = column.children(self.restoration_entry(theme, cx));
                let mut notices = self.general_feedback(theme, cx);
                latest = notices.pop();
                column = column.children(notices);
            } else {
                latest = if pages::is_notices(&self.at) { self.notices_feedback(theme, cx) } else { self.topic_feedback(theme, cx) };
            }
        } else {
            column = column.child(Empty::new("loading", EmptyKind::Loading, "").rows(3).carded());
        }
        let bottom = if latest.is_some() { theme.space(Size::S) } else { unit(SideShell::INSET) };
        let scroll = div()
            .id("settings-body")
            .flex_1()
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
        div().size_full().flex().flex_col().child(scroll).children(latest.map(docked)).into_any_element()
    }
}

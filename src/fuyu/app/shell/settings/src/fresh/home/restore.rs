use app_kit::{
    Lang, Size, Theme,
    button::{Button, ButtonStyle},
    form::{Control, FormEvent, Value},
};
use app_shell_core::settings::Side;
use gpui::{AnyElement, Context, IntoElement, SharedString, Window};

use super::{FreshSettings, pages};
use crate::row::say;

const PAGE_ORDER: &str = "island/layout.pages";

impl FreshSettings {
    fn resets_dress(&self) -> bool {
        pages::is_look(&self.at) && self.at != pages::TEXT
    }

    fn changed_fields(&self, theme: &Theme) -> Vec<(SharedString, Value)> {
        if self.at == pages::HOME && self.side_shown() == Side::Open {
            return Vec::new();
        }
        let sections = if pages::is_look(&self.at) {
            self.body_spec(theme).map(|spec| spec.sections).unwrap_or_default()
        } else {
            self.topic_sections(theme.lang)
        };
        sections
            .into_iter()
            .flat_map(|section| section.fields)
            .filter(|field| !matches!(field.control, Control::CustomEditor { .. } | Control::Records { .. }))
            .filter_map(|field| {
                let (now, usual) = (field.control.value()?, field.default?);
                (std::mem::discriminant(&now) == std::mem::discriminant(&usual) && now != usual).then_some((field.key, usual))
            })
            .collect()
    }

    fn moved_tabs(&self) -> Option<(SharedString, Value)> {
        let layout = &self.known.island.layout;
        let moved = !layout.order.is_empty() || !layout.hidden.is_empty();
        (self.at == pages::HOME && self.side_shown() == Side::Open && moved).then(|| {
            let all = self.known.facts.pages.iter().map(|page| page.key.clone().into()).collect();
            (PAGE_ORDER.into(), Value::Many(all))
        })
    }

    fn moved_items(&self) -> bool {
        self.at == pages::HOME && self.side_shown() == Side::Closed && !self.stage.board.saved.is_empty()
    }

    pub(super) fn page_restore(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.loaded || self.at == pages::DEMO {
            return None;
        }
        let changed = if self.resets_dress() {
            self.stage.pending_edits == 0 && self.dress_changed()
        } else {
            self.moved_items() || self.moved_tabs().is_some() || !self.changed_fields(theme).is_empty()
        };
        let lang = theme.lang;
        let this = cx.weak_entity();
        let id: SharedString = format!("restore-page-{}", self.at).into();
        let ask = if self.resets_dress() {
            say(("重置三种状态，保留字体", "Reset all states, keep font"), lang)
        } else {
            say(("确认恢复默认", "Confirm restore"), lang)
        };
        let label = if lang == Lang::Zh { "恢复默认" } else { "Restore defaults" };
        Some(Button::new(id, label)
            .icon("rotate-ccw")
            .style(ButtonStyle::Ghost)
            .size(Size::S)
            .disabled(!changed)
            .confirm(ask)
            .on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.restore_page(window, cx));
            })
            .into_any_element())
    }

    fn restore_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_act(window, cx);
        if self.resets_dress() {
            self.reset_dress(window, cx);
            return;
        }
        if self.moved_items() {
            self.reset_bar(window, cx);
        }
        if let Some((key, value)) = self.moved_tabs() {
            self.body_event(&FormEvent::Change { key, value }, window, cx);
        }
        let mut done = Vec::new();
        loop {
            let theme = Theme::of(cx);
            let Some((key, value)) = self.changed_fields(&theme).into_iter().find(|(key, _)| !done.contains(key)) else {
                break;
            };
            done.push(key.clone());
            self.body_event(&FormEvent::Change { key, value }, window, cx);
        }
    }
}

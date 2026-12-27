use app_kit::{
    Size, Tone,
    icon::{Icon, IconSource},
    input::draw,
    list::{List, ListEvent, ListSpec, Row},
    text::Text,
};
use gpui::{Context, Entity, Focusable, IntoElement, SharedString, Window};

use super::{SettingsWindow, plugins};
use crate::{Word, pages::PLUGINS, spec::said};

pub(super) struct Named {
    pub id: String,
    title: SharedString,
}

impl SettingsWindow {
    pub(super) fn name_plugins(&mut self, cx: &mut Context<Self>) {
        if self.page != PLUGINS {
            return;
        }
        let lang = self.lang;
        let mut named = self.facts.cards.iter().map(|card| Named {
            id: card.plugin.clone(),
            title: said(&card.title, lang),
        }).collect::<Vec<_>>();
        for entry in &self.facts.entries {
            if self.facts.card(&entry.plugin).is_none() && entry.settings.iter().any(crate::spec::shown) {
                named.push(Named { id: entry.plugin.clone(), title: said(&entry.title, lang) });
            }
        }
        named.sort_by_cached_key(|item| (item.title.to_lowercase(), item.id.clone()));
        if self.loaded && !named.iter().any(|item| Some(&item.id) == self.chosen.as_ref()) {
            self.chosen = named.first().map(|item| item.id.clone());
            self.detail = false;
        }
        let spec = ListSpec {
            name: Word::PluginNames.shared(lang),
            total: named.len(),
            picks: true,
            ..ListSpec::default()
        };
        let rows = named.iter().map(|item| {
            let card = self.facts.card(&item.id);
            let icon = card.and_then(|card| card.icon.clone())
                .unwrap_or_else(|| IconSource::Name("puzzle".into()));
            let mut row = Row::new(item.id.clone(), item.title.clone());
            row.presses = true;
            row.lead = Some(draw(move |_, _| {
                Icon::new(icon.clone()).size(Size::M).into_any_element()
            }));
            if let Some(card) = card {
                let (state, tone, _) = plugins::state(card);
                let runtime = Word::runtime(card.runtime);
                for (label, paint) in [(runtime, Tone::Dim), (state, tone)] {
                    row.meta.push(draw(move |_, _| {
                        Text::plain(label.text(lang), label.shared(lang))
                            .size(Size::S).paint(paint).into_any_element()
                    }));
                }
                row.trail.push(self.plugin_switch(card, cx));
            }
            if named.iter().any(|other| other.id != item.id && other.title == item.title) {
                let id = item.id.clone();
                row.extra = Some(draw(move |_, _| {
                    Text::plain("identifier", id.clone()).size(Size::S).paint(Tone::Dim).into_any_element()
                }));
            }
            row
        }).collect();
        let picked = self.chosen.clone().map(SharedString::from);
        self.names.update(cx, |names, cx| {
            names.respec(spec, cx);
            names.put_rows(0, rows, cx);
            names.pick(picked, cx);
        });
        self.named = named;
    }

    pub(super) fn show_name(&self, cx: &mut Context<Self>) {
        if self.page == PLUGINS
            && let Some(at) = self.named.iter().position(|item| Some(&item.id) == self.chosen.as_ref())
        {
            self.names.update(cx, |names, cx| names.show(at, cx));
        }
    }

    pub(super) fn name_picked(
        &mut self,
        _: &Entity<List>,
        event: &ListEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let ListEvent::Press { id, .. } = event {
            self.turn(PLUGINS, Some(id.to_string()), window, cx);
            self.opened = None;
        }
    }

    pub(super) fn back_to_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.send_typed(window, cx);
        self.detail = false;
        self.first = None;
        self.opened = None;
        window.focus(&self.names.focus_handle(cx), cx);
        cx.notify();
    }
}

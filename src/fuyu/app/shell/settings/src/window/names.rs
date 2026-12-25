use std::mem;

use app_kit::{
    Opt, Size,
    icon::{Icon, IconSource},
    input::draw,
    list::{List, ListEvent, ListSpec, Row},
    select::Select,
};
use gpui::{
    AnyElement, Context, Entity, IntoElement, ParentElement, SharedString, Styled, Window, div,
};

use super::{SettingsWindow, frame::Room};
use crate::{
    Word, deputy,
    pages::{self, PLUGIN_SETTINGS, PLUGINS},
};

#[derive(Clone)]
pub(super) struct Named {
    id: String,
    title: SharedString,
    icon: IconSource,
}

impl SettingsWindow {
    pub(super) fn name_plugins(&mut self, cx: &mut Context<Self>) {
        if self.page != PLUGIN_SETTINGS {
            return;
        }
        self.named = pages::by_plugin(&self.now())
            .into_iter()
            .map(|(id, section)| {
                let icon = if id == deputy::KEY {
                    "shield-check"
                } else {
                    "puzzle"
                };
                let mut cards = self.facts.cards.iter();
                let card = cards.find(|card| card.plugin == id);
                Named {
                    icon: card
                        .and_then(|card| card.icon.clone())
                        .unwrap_or_else(|| IconSource::Name(icon.into())),
                    title: section.title,
                    id,
                }
            })
            .collect();
        if self.loaded && self.chosen.is_none() {
            self.chosen = self.named.first().map(|named| named.id.clone());
        }
        let spec = ListSpec {
            name: Word::PluginNames.shared(self.lang),
            total: self.named.len(),
            groups: Vec::new(),
            picks: true,
            tallest: None,
            empty: None,
        };
        let rows = self.named.iter().map(|named| {
            let icon = named.icon.clone();
            let mut row = Row::new(named.id.clone(), named.title.clone());
            row.lead = Some(draw(move |_, _| {
                Icon::new(icon.clone()).size(Size::S).into_any_element()
            }));
            row
        });
        let rows = rows.collect();
        let picked = self.shown_plugin().map(SharedString::from);
        self.names.update(cx, |names, cx| {
            names.respec(spec, cx);
            names.put_rows(0, rows, cx);
            names.pick(picked, cx);
        });
    }

    pub(super) fn shown_plugin(&self) -> Option<String> {
        let chosen = self.chosen.as_deref();
        self.named
            .iter()
            .find(|named| Some(named.id.as_str()) == chosen)
            .or(self.named.first())
            .map(|named| named.id.clone())
    }

    pub(super) fn show_name(&self, cx: &mut Context<Self>) {
        let shown = self.shown_plugin();
        let at = self
            .named
            .iter()
            .position(|named| Some(&named.id) == shown.as_ref());
        if let Some(at) = at {
            self.names.update(cx, |names, cx| names.show(at, cx));
        }
    }

    pub(super) fn land(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !mem::take(&mut self.landing) || self.page != PLUGIN_SETTINGS {
            return;
        }
        let Some(asked) = self.chosen.clone() else {
            return;
        };
        let is_named = self.named.iter().any(|named| named.id == asked);
        if !is_named && self.facts.cards.iter().any(|card| card.plugin == asked) {
            self.chosen = None;
            self.opened = Some(asked.clone());
            self.turn(PLUGINS, Some(asked), window, cx);
        } else {
            self.show_name(cx);
        }
    }

    pub(super) fn name_picked(
        &mut self,
        _: &Entity<List>,
        event: &ListEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let ListEvent::Pick { id, .. } = event {
            self.turn(PLUGIN_SETTINGS, Some(id.to_string()), window, cx);
        }
    }

    pub(super) fn has_names(&self) -> bool {
        self.page == PLUGIN_SETTINGS && self.named.len() > 1
    }

    pub(super) fn names(&self, room: Room, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.has_names() {
            return None;
        }
        if room == Room::Wide {
            return Some(
                div()
                    .size_full()
                    .child(self.names.clone())
                    .into_any_element(),
            );
        }
        let options = self
            .named
            .iter()
            .map(|named| Opt::new(named.id.clone(), named.title.clone()).icon(named.icon.clone()));
        let this = cx.entity().downgrade();
        let select = Select::new("names", Word::PluginNames.shared(self.lang), options)
            .value(self.shown_plugin().unwrap_or_default())
            .search(true)
            .on_pick(move |id, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.turn(PLUGIN_SETTINGS, Some(id.to_string()), window, cx);
                });
            });
        Some(select.into_any_element())
    }
}

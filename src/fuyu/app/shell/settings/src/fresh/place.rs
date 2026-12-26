use gpui::{Context, Window, point, px};
use serde::{Deserialize, Serialize};

use super::{FreshSettings, SettingsLayout, pages, panels::Panel, plugins::Shown};

#[derive(Debug, Serialize, Deserialize)]
pub struct SettingsPlace {
    page: String,
    panel: Panel,
    search: String,
    filter: Shown,
    plugins: String,
    scroll: f32,
    list: f32,
}

impl FreshSettings {
    pub fn arrange(&mut self, layout: SettingsLayout, cx: &mut Context<Self>) {
        self.panels.layout = layout;
        self.panels.look_again(&self.known, cx);
    }

    pub fn bookmark(&mut self, window: &mut Window, cx: &mut Context<Self>) -> SettingsPlace {
        self.send_typed(window, cx);
        self.sized(window, cx);
        SettingsPlace {
            page: self.at.to_string(),
            panel: self.panels.panel,
            search: self.panels.query.to_string(),
            filter: self.shelf.shown,
            plugins: self.shelf.query.to_string(),
            scroll: self.scroll.offset().y.into(),
            list: self.shelf.scroll.0.borrow().base_handle.offset().y.into(),
        }
    }

    pub fn resume(&mut self, place: SettingsPlace, window: &mut Window, cx: &mut Context<Self>) {
        let SettingsPlace { page, panel, search, filter, plugins, scroll, list } = place;
        let valid = pages::PAGES.iter().any(|one| one.0 == page) || pages::ABOUT.0 == page || pages::plugin_of(&page).is_some();
        if valid {
            self.go(page.into(), window, cx);
        }
        self.shelf.shown = filter;
        self.shelf.query = plugins.clone().into();
        self.shelf.search.update(cx, |input, cx| input.set_text(plugins, window, cx));
        self.panels.panel = panel;
        self.panels.query = search.clone().into();
        self.panels.search.update(cx, |input, cx| input.set_text(search, window, cx));
        self.panels.look_again(&self.known, cx);
        self.pending_scroll = Some((scroll, list));
        self.restore_scroll(cx);
    }

    pub(super) fn restore_scroll(&mut self, cx: &mut Context<Self>) {
        if !self.loaded || self.pending_scroll.is_none() {
            return;
        }
        let cards = &self.known.facts.cards;
        if let Some(plugin) = pages::plugin_of(&self.at) {
            if !cards.iter().any(|card| card.plugin == plugin) {
                return;
            }
            if let Some(top) = pages::above(&self.at, cards) {
                self.panels.point(&self.at, &top.into(), cx);
            }
        } else if matches!(self.at.as_ref(), pages::CORE | pages::OTHER) && cards.is_empty() {
            return;
        }
        if let Some((scroll, list)) = self.pending_scroll.take() {
            self.scroll.set_offset(point(px(0.0), px(scroll)));
            self.shelf.scroll.0.borrow().base_handle.set_offset(point(px(0.0), px(list)));
            cx.notify();
        }
    }
}

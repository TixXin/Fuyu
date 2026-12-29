use gpui::{Context, Window, point, px};
use serde::{Deserialize, Serialize};

use super::{FreshSettings, SettingsLayout, pages, panels::Panel, plugins::Filter};

#[derive(Debug, Serialize, Deserialize)]
pub struct SettingsPlace {
    page: String,
    panel: Panel,
    search: String,
    filter: Filter,
    plugins: String,
    scroll: f32,
    #[serde(default)]
    plugin_line: (usize, f32),
    #[serde(default)]
    market_line: (usize, f32),
}

impl FreshSettings {
    pub fn arrange(&mut self, layout: SettingsLayout, cx: &mut Context<Self>) {
        self.panels.arrange(layout);
        self.panels.look_again(cx);
    }

    pub fn bookmark(&mut self, window: &mut Window, cx: &mut Context<Self>) -> SettingsPlace {
        self.send_typed(window, cx);
        self.sized(window, cx);
        let (filter, plugins, plugin_line) = self.shelf.bookmark();
        SettingsPlace {
            page: self.at.to_string(),
            panel: self.panels.panel,
            search: self.panels.query.to_string(),
            filter,
            plugins,
            scroll: self.scroll.offset().y.into(),
            plugin_line,
            market_line: self.market.line(),
        }
    }

    pub fn resume(&mut self, place: SettingsPlace, window: &mut Window, cx: &mut Context<Self>) {
        let SettingsPlace { page, panel, search, filter, plugins, scroll, plugin_line, market_line } = place;
        if pages::is_known(&page) {
            self.go(page.into(), window, cx);
            self.trail = super::trail::Trail::default();
        }
        self.shelf.resume(filter, plugins, window, cx);
        self.panels.panel = panel;
        self.panels.query = search.clone().into();
        self.panels.search.update(cx, |input, cx| input.set_text(search, window, cx));
        self.panels.look_again(cx);
        self.pending_scroll = Some((scroll, plugin_line, market_line));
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
            if let Some(top) = pages::above(&self.at) {
                self.panels.point(&self.at, &top.into(), cx);
            }
        } else if matches!(self.at.as_ref(), pages::PLUGIN_LIST) && cards.is_empty() {
            return;
        }
        if let Some((scroll, plugin_line, market_line)) = self.pending_scroll.take() {
            self.scroll.set_offset(point(px(0.0), px(scroll)));
            self.shelf.restore_line(plugin_line);
            self.market.restore_line(market_line);
            cx.notify();
        }
    }
}

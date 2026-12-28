use app_kit::form::Value;
use app_shell_core::{settings::IslandSettings, bar::items::Placement, desktop::settings::Saved, pages::layout::Dock};
use gpui::{Context, Window};
use serde_json::Value as Json;

use super::{FreshSettings, kept::read, pages};
use crate::{Proxy, Source, desktop, proxy, spec, tray, window::writes::Write};

pub(super) enum Before {
    Value(Value),
    Bar(Vec<Placement>),
    Size(Box<IslandSettings>),
    Proxy(Box<Proxy>),
    Widgets(Box<Saved>),
    Tray(Vec<String>),
    Page { hidden: bool, dock: Dock },
    Table { from: Json, to: Json },
    Market { beta_of: Option<String>, on: bool },
}

impl FreshSettings {
    pub(super) fn before(&self, key: &str, value: Option<Value>) -> Option<Before> {
        let known = &self.known;
        if pages::is_on_bar(key) {
            Some(Before::Bar(known.island.bar_items.clone()))
        } else if key.starts_with(proxy::PREFIX) {
            Some(Before::Proxy(Box::new(known.proxy.clone())))
        } else if desktop::is_card(key) {
            Some(Before::Widgets(Box::new(known.desktop.clone())))
        } else if tray::is_card(key) {
            Some(Before::Tray(known.tray.cards.clone()))
        } else {
            value.map(Before::Value)
        }
    }

    pub(super) fn return_to(&mut self, key: &str, before: Before, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let known = &mut self.known;
        let write: Write = match before {
            Before::Value(value) if spec::parts(key).is_some_and(|(plugin, _)| pages::plugin_of(&self.at) == Some(plugin)) => return self.return_plugin(key, value, window, cx),
            Before::Value(value) => return self.topic_change(key, &value, window, cx),
            Before::Table { from, to } => return self.return_table(key, from, &to, window, cx),
            Before::Market { beta_of, on } => {
                let shop = known.facts.shop.as_mut();
                match &beta_of {
                    None => shop.into_iter().for_each(|shop| shop.by_itself = on),
                    Some(plugin) => shop.into_iter().flat_map(|shop| &mut shop.goods).filter(|good| good.id == *plugin).for_each(|good| good.beta = on),
                }
                Box::new(move |source: &dyn Source| match &beta_of {
                    None => source.update_by_itself(on).map(|()| None),
                    Some(plugin) => source.take_betas(plugin, on).map(|()| None),
                })
            }
            Before::Bar(items) => known.keep_bar(items),
            Before::Size(size) => known.keep_size(*size),
            Before::Page { hidden, dock } => known.seat_page(key, hidden, dock),
            Before::Proxy(before) => known.swap_proxy(*before),
            Before::Tray(cards) => {
                known.tray.cards.clone_from(&cards);
                Box::new(move |source: &dyn Source| {
                    let mut now = read(source.tray())?;
                    now.cards = cards;
                    source.set_tray(&now)
                })
            }
            Before::Widgets(before) => {
                let key = key.to_owned();
                desktop::put_back(&mut known.desktop, &before, &key);
                Box::new(move |source: &dyn Source| {
                    let now = read(source.desktop())?;
                    let mut next = now.clone();
                    desktop::put_back(&mut next, &before, &key);
                    if source.set_desktop_from(&now, &next)? == crate::DesktopSave::Conflict {
                        return Err("conflict".to_owned());
                    }
                    Ok(None)
                })
            }
        };
        self.tell(move |source| write(source).map(|_| ()), window, cx);
        self.reload(cx);
        true
    }
}

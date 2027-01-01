use std::sync::Arc;

use app_kit::{Theme, form::Value};
use app_shell_core::{settings::IslandSettings, bar::items::Placement};
use futures::channel::oneshot;
use gpui::{Context, SharedString, Window};

use super::{FreshSettings, kept::{Widgets, read}, pages, topics::Stage};
use crate::{Proxy, Source, desktop, proxy, spec, tray, writes::Write};

#[derive(Clone, Copy)]
pub(super) enum Again {
    Page,
    Restore,
}

pub(super) enum Before {
    Field(Option<Arc<super::plugin_edit::FieldStep>>),
    Beside(std::rc::Rc<super::topics::order::BesideStep>),
    Apps(Box<crate::AppListUndo>),
    Value(Value),
    Gesture(Option<SharedString>),
    Turn(super::topics::turn::Saved),
    Bar(Vec<Placement>),
    Visibility(Arc<super::places::bar::Saved>),
    Preview(Box<(IslandSettings, IslandSettings)>),
    Proxy(Box<Proxy>),
    Widgets(Box<Widgets>),
    Tray(Vec<String>),
    Seat(Option<Arc<super::places::seat::Change>>),
    Table(Arc<super::plugin_edit::table_undo::TableUndo>),
    Market { beta_of: Option<String>, on: bool },
}

pub(super) fn put_tray_back(cards: Vec<String>) -> Write {
    Box::new(move |source| {
        let mut now = read(source.tray())?;
        now.cards = cards;
        source.set_tray(&now)
    })
}

impl FreshSettings {
    pub(super) fn before(&self, key: &str, value: Option<Value>) -> Option<Before> {
        if super::open_apps::List::from_key(key).is_some() || crate::TurnField::from_key(key).is_some() {
            return None;
        }
        let known = &self.known;
        if pages::is_on_bar(key) {
            Some(Before::Bar(known.island.bar_items.clone()))
        } else if key.starts_with(proxy::PREFIX) {
            Some(Before::Proxy(Box::new(known.proxy.clone())))
        } else if desktop::is_card(key) {
            Some(Before::Widgets(Box::new(known.widgets_before(key))))
        } else if tray::is_card(key) {
            Some(Before::Tray(known.tray.cards.clone()))
        } else {
            value.map(Before::Value)
        }
    }

    pub(super) fn put_widgets_back(
        &mut self, key: &str, widgets: Box<Widgets>, again: Again, window: &mut Window, cx: &mut Context<Self>,
    ) -> bool {
        let Some(write) = self.known.put_widgets(key, &widgets) else { return true };
        let (sent, answer) = oneshot::channel();
        self.tell(move |source| {
            let result = write(source);
            let _ = sent.send(result.is_ok());
            result
        }, window, cx);
        self.reload(cx);
        let key = SharedString::from(key.to_owned());
        cx.spawn_in(window, async move |this, cx| {
            if answer.await != Ok(false) {
                return;
            }
            let _ = this.update(cx, |this, cx| match again {
                Again::Page => {
                    let lang = Theme::of(cx).lang;
                    let title = this.known.facts.widgets.iter()
                        .find(|offer| desktop::card_key(&offer.key) == key)
                        .map_or_else(|| key.clone(), |offer| offer.name(lang));
                    this.remember_as(key, title, Some(Before::Widgets(widgets)), Stage::Missed, cx);
                }
                Again::Restore => this.miss_restore_undo(key, Before::Widgets(widgets), cx),
            });
        }).detach();
        true
    }

    pub(super) fn return_to(&mut self, key: &str, before: Before, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let known = &mut self.known;
        let write: Write = match before {
            Before::Value(value) if spec::parts(key).is_some_and(|(plugin, _)| pages::plugin_of(&self.at) == Some(plugin)) => return self.return_plugin(key, value, window, cx),
            Before::Value(value) => return self.topic_change(key, &value, window, cx),
            Before::Apps(_) | Before::Table(_) | Before::Field(_) | Before::Beside(_) | Before::Gesture(_) | Before::Turn(_) => return false,
            Before::Market { beta_of, on } => {
                let shop = Arc::make_mut(&mut known.facts).shop.as_mut();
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
            Before::Visibility(_) => return false,
            Before::Preview(size) => known.keep_preview(size.1, size.0),
            Before::Seat(_) => return false,
            Before::Proxy(before) => known.swap_proxy(*before),
            Before::Tray(cards) => {
                known.tray.cards.clone_from(&cards);
                put_tray_back(cards)
            }
            Before::Widgets(widgets) => return self.put_widgets_back(key, widgets, Again::Page, window, cx),
        };
        self.tell(write, window, cx);
        self.reload(cx);
        true
    }
}

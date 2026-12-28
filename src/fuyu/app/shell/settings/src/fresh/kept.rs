use app_kit::form::Value;
use app_shell_core::{bar::items::Placement, pages::layout::{Dock, PageLayout}, settings::IslandSettings};

use super::{FreshSettings, known::Known};
use crate::{
    Source, desktop, island, language, look, mac, proxy::{self, Draft}, row, spec, tray, window::writes::Write, wings,
};

pub(super) fn read<T>((now, trouble): (T, Option<String>)) -> Result<T, String> {
    trouble.map_or(Ok(now), Err)
}

impl Known {
    pub(super) fn seat_page(&mut self, page: &str, hidden: bool, dock: Dock) -> Write {
        let seat = move |layout: &mut PageLayout, page: &str| {
            layout.set_hidden(page, hidden);
            layout.set_dock(page, dock);
        };
        seat(&mut self.island.layout, page);
        let page = page.to_owned();
        Box::new(move |source: &dyn Source| {
            let mut now = read(source.island())?;
            seat(&mut now.layout, &page);
            source.set_island(&now)
        })
    }

    pub(super) fn keep(&mut self, key: &str, value: &Value) -> Option<Write> {
        if super::topics::gestures::handles(key) || super::topics::docks::handles(key) {
            return None;
        }
        let (name, new) = (key.to_owned(), value.clone());
        if key.starts_with(row::PREFIX) {
            let facts = self.facts.clone();
            return island::store(&mut self.island, &facts, key, value).then(|| {
                Box::new(move |source: &dyn Source| {
                    let mut now = read(source.island())?;
                    island::store(&mut now, &facts, &name, &new);
                    source.set_island(&now)
                }) as Write
            });
        }
        if key.starts_with(look::PREFIX) {
            let mut now = self.look.shown.clone();
            return look::store(&mut now, key, value).then(|| {
                Box::new(move |source: &dyn Source| {
                    let mut now = read(source.look())?;
                    look::store(&mut now, &name, &new);
                    source.set_look(&now)
                }) as Write
            });
        }
        if key.starts_with(desktop::PREFIX) {
            return desktop::store(&mut self.desktop, key, value).then(|| {
                Box::new(move |source: &dyn Source| {
                    let now = read(source.desktop())?;
                    let mut next = now.clone();
                    if desktop::store(&mut next, &name, &new) && source.set_desktop_from(&now, &next)? == crate::DesktopSave::Conflict {
                        return Err("conflict".to_owned());
                    }
                    Ok(None)
                }) as Write
            });
        }
        if key.starts_with(tray::PREFIX) {
            let cards = self.tray_cards.clone();
            return tray::store(&mut self.tray, &cards, key, value).then(|| {
                Box::new(move |source: &dyn Source| {
                    let mut now = read(source.tray())?;
                    tray::store(&mut now, &cards, &name, &new);
                    source.set_tray(&now)
                }) as Write
            });
        }
        if key.starts_with(wings::PREFIX) {
            return wings::store(&mut self.wings, key, value).then(|| {
                Box::new(move |source: &dyn Source| {
                    let mut now = read(source.wings())?;
                    wings::store(&mut now, &name, &new);
                    source.set_wings(&now)
                }) as Write
            });
        }
        if key.starts_with(mac::PREFIX) {
            return mac::store(&mut self.mac, key, value).then(|| {
                Box::new(move |source: &dyn Source| {
                    let mut now = read(source.mac())?;
                    mac::store(&mut now, &name, &new);
                    source.set_mac(&now)
                }) as Write
            });
        }
        if key == language::KEY {
            let picked = language::read(value)?;
            self.language = picked;
            return Some(Box::new(move |source| source.set_language(picked)));
        }
        let (plugin, name, kept) = spec::change(&mut self.facts.entries, key, value)?;
        Some(Box::new(move |source| source.set(&plugin, &name, kept).map(|()| None)))
    }

    pub(super) fn keep_size(&mut self, size: IslandSettings) -> Write {
        app_shell_ui::wear_size(&mut self.island, &size);
        Box::new(move |source: &dyn Source| {
            let mut now = read(source.island())?;
            app_shell_ui::wear_size(&mut now, &size);
            source.set_island(&now)
        })
    }

    pub(super) fn keep_bar(&mut self, items: Vec<Placement>) -> Write {
        self.island.bar_items.clone_from(&items);
        Box::new(move |source: &dyn Source| {
            let mut now = read(source.island())?;
            now.bar_items = items;
            source.set_island(&now)
        })
    }

    fn use_proxy(&mut self) -> Result<Write, crate::Word> {
        let next = self.draft.checked()?;
        self.draft = Draft::of(&next);
        self.proxy = next.clone();
        Ok(Box::new(move |source| source.set_proxy(&next)))
    }

    pub(super) fn keep_proxy(&mut self, key: &str, value: &Value) -> Option<Write> {
        if key == proxy::PASSWORD {
            let Value::Text(text) = value else { return None };
            let password = Some(text.to_string()).filter(|text| !text.is_empty());
            self.facts.proxy_password = Some(password.is_some());
            return Some(Box::new(move |source| source.set_proxy_password(password.as_deref()).map(|()| None)));
        }
        let before = self.draft.mode;
        if !self.draft.take(key, value) || self.draft.mode == before || self.draft.mode == proxy::ProxyMode::Manual {
            return None;
        }
        self.use_proxy().ok()
    }

    pub(super) fn swap_proxy(&mut self, proxy: proxy::Proxy) -> Write {
        self.draft = Draft::of(&proxy);
        self.proxy = proxy.clone();
        Box::new(move |source| source.set_proxy(&proxy))
    }

    pub(super) fn save_proxy(&mut self) -> Result<Write, crate::Word> {
        self.use_proxy()
    }

    pub(super) fn same_draft(&mut self, before: &Self) {
        if before.draft != Draft::of(&before.proxy) {
            self.draft = before.draft.clone();
        }
    }
}

impl FreshSettings {
    pub(super) fn written(&mut self, key: &str, value: &Value) -> Option<Write> {
        if key.starts_with(proxy::PREFIX) { self.known.keep_proxy(key, value) } else { self.known.keep(key, value) }
    }
}

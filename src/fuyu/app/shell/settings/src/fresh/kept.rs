mod patch;

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use app_kernel::{PluginRecord, PluginState, PluginStates, Status};
use app_kit::form::Value;
use app_shell_core::{
    bar::items::Placement,
    desktop::{cards::Card, settings::Saved},
    settings::{IslandSettings, LookSettings},
    tray::TraySettings,
    wing::WingSettings,
};

use super::{FreshSettings, known::Known};
use self::patch::{edit_bar_items, edit_part};
use app_shell_core::pages::layout::Dock;
use crate::{
    DesktopSave, Facts, Source, desktop, island, language, look, mac, proxy::{self, Draft}, row, tray,
    writes::Write, wings,
};

#[derive(Clone)]
pub(super) enum Provider {
    Installed(PluginState),
    Absent,
}

pub(super) type Providers = HashMap<String, Provider>;

pub(super) fn providers(before: Option<PluginStates>, after: Option<PluginStates>, facts: &Facts, desk: &Saved) -> Providers {
    let (Some(before), Some(after)) = (before, after) else { return Providers::new() };
    let installed = facts.cards.iter().filter_map(|card| {
        let id = &card.plugin;
        let (Some(PluginRecord::Installed(first)), Some(PluginRecord::Installed(last))) =
            (before.get(id), after.get(id)) else { return None };
        let unreadable = !first.readable() && !last.readable() && first.since == last.since;
        let settled = (first.same_package(last) == Some(true) || unreadable)
            && first.runtime == card.runtime
            && first.version.as_ref() == Some(&card.version)
            && !first.update_pending
            && !last.update_pending
            && !matches!(card.status, Status::Updating)
            && !matches!(first.status, Some(Status::Updating))
            && !matches!(last.status, Some(Status::Updating));
        settled.then(|| (id.clone(), Provider::Installed(first.clone())))
    });
    let absent = desk.cards.items.iter().map(|card| &card.plugin).filter(|&id| {
        !before.contains_key(id)
            && !after.contains_key(id)
            && !facts.has_plugin(id)
            && !facts.widgets.iter().any(|offer| offer.key.rsplit_once('#').is_some_and(|(plugin, _)| plugin == id))
    });
    installed.chain(absent.map(|id| (id.clone(), Provider::Absent))).collect()
}

pub(super) struct Widgets {
    saved: Saved,
    owner: Option<PluginState>,
}

fn group(saved: &Saved, key: &str) -> Vec<Card> {
    let is_it = |card: &&Card| desktop::card_key(&format!("{}#{}", card.plugin, card.widget)) == key;
    saved.cards.items.iter().filter(is_it).cloned().collect()
}

fn renumber(next: &mut Saved, original: &Saved, current: &Saved) {
    let kept = original.cards.items.len();
    if next.cards.items.len() <= kept || current.cards.made <= original.cards.made {
        return;
    }
    next.cards.made = current.cards.made;
    for card in next.cards.items.iter_mut().skip(kept) {
        next.cards.made = next.cards.made.saturating_add(1);
        card.id = next.cards.made.to_string();
    }
}

fn settled(saved: DesktopSave) -> Result<Option<PathBuf>, String> {
    match saved {
        DesktopSave::Saved | DesktopSave::Unchanged => Ok(None),
        DesktopSave::Conflict => Err("conflict".to_owned()),
    }
}

pub(super) fn read<T>((now, trouble): (T, Option<String>)) -> Result<T, String> {
    trouble.map_or(Ok(now), Err)
}

impl Known {
    #[cfg_attr(not(test), expect(dead_code))]
    fn seat_page(&mut self, page: &str, hidden: bool, dock: Dock) -> Write {
        let page = page.to_owned();
        Box::new(move |source| {
            let desk = source.review_desk().ok_or("unavailable")?;
            patch::edit_page_seat(&desk.kept, &page, hidden, dock)
        })
    }

    pub(super) fn keep(&mut self, key: &str, value: &Value) -> Option<Write> {
        if super::open_apps::List::from_key(key).is_some() || super::topics::gestures::handles(key) || super::topics::docks::handles(key)
            || super::topics::wheel::handles(key) || crate::TurnField::from_key(key).is_some()
        {
            return None;
        }
        let (name, new) = (key.to_owned(), value.clone());
        if key.starts_with(row::PREFIX) {
            let facts = Arc::clone(&self.facts);
            if key == "island/layout.pages" {
                let from = self.island.clone();
                if !island::store(&mut self.island, &facts, key, value) {
                    return None;
                }
                let mut proposed = self.island.clone();
                return Some(Box::new(move |source| {
                    let snapshot = source.island_snapshot();
                    if snapshot.shown.layout.order != from.layout.order || snapshot.shown.layout.hidden != from.layout.hidden {
                        return Err("conflict".into());
                    }
                    let raw = snapshot.raw.map_err(|_| "conflict".to_owned())?;
                    let edit = crate::IslandEdit::plan(&raw, &from, &mut proposed, &facts, &name, &new, [false; 2]).map_err(|_| "conflict".to_owned())?;
                    source.edit_island(&edit).map_err(|why| match why {
                        crate::IslandError::Conflict => "conflict".to_owned(),
                        crate::IslandError::Other(detail) => detail,
                        _ => String::new(),
                    })
                }));
            }
            return island::store(&mut self.island, &facts, key, value).then(|| {
                Box::new(move |source: &dyn Source| {
                    if let Some(desk) = source.review_desk() {
                        return edit_part(&desk.kept, "island", IslandSettings::cleaned, move |now| {
                            island::store(now, &facts, &name, &new)
                        });
                    }
                    let mut now = read(source.island())?;
                    island::store(&mut now, &facts, &name, &new);
                    source.set_island(&now)
                }) as Write
            });
        }
        if key.starts_with(look::PREFIX) {
            let before = self.look.shown.clone();
            let mut now = before.clone();
            return look::store(&mut now, key, value).then(|| {
                self.look.shown = now.clone();
                self.look.preview(&before, &now);
                Box::new(move |source: &dyn Source| {
                    if let Some(desk) = source.review_desk() {
                        return edit_part(&desk.kept, "look", LookSettings::cleaned, move |now| {
                            look::store(now, &name, &new)
                        });
                    }
                    let mut now = read(source.look())?;
                    look::store(&mut now, &name, &new);
                    source.set_look(&now)
                }) as Write
            });
        }
        if key.starts_with(desktop::PREFIX) {
            return self.keep_desktop(key, value);
        }
        if key.starts_with(tray::PREFIX) {
            let cards = self.tray_cards.clone();
            return tray::store(&mut self.tray, &cards, key, value).then(|| {
                Box::new(move |source: &dyn Source| {
                    if let Some(desk) = source.review_desk() {
                        return edit_part(&desk.kept, "tray", TraySettings::cleaned, move |now| {
                            tray::store(now, &cards, &name, &new)
                        });
                    }
                    let mut now = read(source.tray())?;
                    tray::store(&mut now, &cards, &name, &new);
                    source.set_tray(&now)
                }) as Write
            });
        }
        if key.starts_with(wings::PREFIX) {
            return wings::store(&mut self.wings, key, value).then(|| {
                Box::new(move |source: &dyn Source| {
                    if let Some(desk) = source.review_desk() {
                        return edit_part(&desk.kept, "wings", WingSettings::cleaned, move |now| {
                            wings::store(now, &name, &new)
                        });
                    }
                    let mut now = read(source.wings())?;
                    wings::store(&mut now, &name, &new);
                    source.set_wings(&now)
                }) as Write
            });
        }
        if key.starts_with(mac::PREFIX) {
            return mac::store(&mut self.mac, key, value).then(|| {
                Box::new(move |source: &dyn Source| {
                    if let Some(desk) = source.review_desk() {
                        return edit_part(&desk.kept, "mac", |now| now, move |now| {
                            mac::store(now, &name, &new)
                        });
                    }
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
        None
    }

    fn provider(&self, card: &Card, restoring: bool) -> Option<Provider> {
        let provider = self.providers.get(&card.plugin)?;
        let key = format!("{}#{}", card.plugin, card.widget);
        match provider {
            Provider::Installed(owner)
                if owner.declares_widget(&card.widget) == Some(true)
                    && (restoring || self.facts.widgets.iter().any(|offer| offer.key == key)) =>
            {
                Some(provider.clone())
            }
            Provider::Absent if restoring => Some(Provider::Absent),
            _ => None,
        }
    }

    pub(super) fn widgets_before(&self, key: &str) -> Widgets {
        let owner = self.providers.iter().find_map(|(plugin, provider)| match provider {
            Provider::Installed(owner) if key.starts_with(desktop::card_key(&format!("{plugin}#")).as_ref()) => {
                Some(owner.clone())
            }
            _ => None,
        });
        Widgets { saved: self.desktop.clone(), owner }
    }

    pub(super) fn remove_desktop_card(&mut self, id: &str) -> Option<Write> {
        let original = self.desktop.clone();
        let card = original.cards.get(id)?.clone();
        let mut proposed = original.clone();
        proposed.cards.remove(id)?;
        let expected = match self.providers.get(&card.plugin) {
            Some(Provider::Installed(owner)) => {
                app_kernel::PluginStates::from([(card.plugin.clone(), PluginRecord::Installed(owner.clone()))])
            }
            Some(Provider::Absent) => app_kernel::PluginStates::new(),
            None => return Some(Box::new(|_| settled(DesktopSave::Conflict))),
        };
        self.desktop = proposed.clone();
        let id = id.to_owned();
        Some(Box::new(move |source: &dyn Source| {
            read(source.desktop())?;
            settled(source.set_desktop_card_from(&original, &proposed, &id, &expected)?)
        }))
    }

    pub(super) fn put_widgets(&mut self, key: &str, before: &Widgets) -> Option<Write> {
        let (had, now) = (group(&before.saved, key), group(&self.desktop, key));
        if had == now {
            return None;
        }
        let original = self.desktop.clone();
        let mut proposed = original.clone();
        let fits = if had.is_empty() {
            let made = before.saved.cards.made;
            let added = now.iter()
                .filter_map(|card| Some((card.id.parse::<u64>().ok().filter(|number| *number > made)?, &card.id)))
                .min();
            added.and_then(|(_, id)| proposed.cards.remove(id)).is_some()
        } else if now.is_empty() {
            for mut card in had {
                proposed.cards.made = proposed.cards.made.saturating_add(1);
                card.id = proposed.cards.made.to_string();
                proposed.cards.items.push(card);
            }
            true
        } else {
            false
        };
        let Some(owner) = before.owner.clone().filter(|_| fits) else {
            return Some(Box::new(|_| settled(DesktopSave::Conflict)));
        };
        self.desktop = proposed.clone();
        Some(Box::new(move |source: &dyn Source| {
            let current = read(source.desktop())?;
            renumber(&mut proposed, &original, &current);
            settled(source.undo_desktop_widget_from(&original, &proposed, &owner)?)
        }))
    }

    fn keep_desktop(&mut self, key: &str, value: &Value) -> Option<Write> {
        let original = self.desktop.clone();
        if !desktop::store(&mut self.desktop, key, value) || self.desktop == original {
            return None;
        }
        let mut proposed = self.desktop.clone();
        if original.cards == proposed.cards {
            return Some(Box::new(move |source: &dyn Source| {
                read(source.desktop())?;
                settled(source.set_desktop_from(&original, &proposed)?)
            }));
        }
        let changed = original.cards.items.iter().find(|&card| proposed.cards.get(&card.id) != Some(card));
        let target = changed.or_else(|| proposed.cards.items.get(original.cards.items.len()));
        let provider = target.and_then(|card| {
            let restoring = card.click_through
                && proposed.cards.get(&card.id).is_some_and(|next| !next.click_through);
            self.provider(card, restoring)
        });
        Some(Box::new(move |source: &dyn Source| {
            let current = read(source.desktop())?;
            renumber(&mut proposed, &original, &current);
            settled(match provider {
                Some(Provider::Installed(owner)) => {
                    source.set_desktop_widget_from(&original, &proposed, Some(&owner))?
                }
                Some(Provider::Absent) => source.set_desktop_widget_from(&original, &proposed, None)?,
                None => DesktopSave::Conflict,
            })
        }))
    }

    pub(super) fn keep_preview(&mut self, from: IslandSettings, size: IslandSettings) -> Write {
        if self.island == from {
            self.island.clone_from(&size);
        }
        Box::new(move |source: &dyn Source| {
            let snapshot = source.island_snapshot();
            let edit = crate::IslandEdit::preview_change(&snapshot, &from, &size).map_err(|_| "conflict".to_owned())?;
            source.edit_island(&edit).map_err(|why| match why {
                crate::IslandError::Conflict => "conflict".to_owned(),
                crate::IslandError::Other(detail) => detail,
                _ => String::new(),
            })
        })
    }

    pub(super) fn keep_bar(&mut self, items: Vec<Placement>) -> Write {
        self.island.bar_items.clone_from(&items);
        Box::new(move |source: &dyn Source| {
            if let Some(desk) = source.review_desk() {
                return edit_bar_items(&desk.kept, &items);
            }
            let mut now = read(source.island())?;
            now.bar_items = items;
            source.set_island(&now)
        })
    }

    fn use_proxy(&mut self) -> Result<Write, crate::Word> {
        let next = self.draft.checked_keeping(&self.proxy)?;
        self.draft = Draft::of(&next);
        self.proxy = next.clone();
        Ok(Box::new(move |source| source.set_proxy(&next)))
    }

    pub(super) fn keep_proxy(&mut self, key: &str, value: &Value) -> Result<Option<Write>, crate::Word> {
        if key == proxy::PASSWORD {
            let Value::Text(text) = value else { return Ok(None) };
            let password = Some(text.to_string()).filter(|text| !text.is_empty());
            return Ok(Some(Box::new(move |source| source.set_proxy_password(password.as_deref()).map(|()| None))));
        }
        let before = self.draft.mode;
        if !self.draft.take(key, value) || self.draft.mode == before || self.draft.mode == proxy::ProxyMode::Manual {
            return Ok(None);
        }
        self.use_proxy().map(Some)
    }

    pub(super) fn swap_proxy(&mut self, proxy: proxy::Proxy) -> Write {
        self.draft = Draft::of(&proxy);
        self.proxy = proxy.clone();
        Box::new(move |source| source.set_proxy(&proxy))
    }

    pub(super) fn save_proxy(&self, password: Option<String>) -> Result<(proxy::Proxy, Write), crate::Word> {
        let next = self.draft.checked_keeping(&self.proxy)?;
        let previous = self.proxy.clone();
        let saved = next.clone();
        let password = password.filter(|text| !text.is_empty());
        let write: Write = Box::new(move |source| {
            let aside = source.set_proxy(&saved)?;
            if let Some(password) = password.as_deref()
                && let Err(why) = source.set_proxy_password(Some(password))
            {
                let _ = source.set_proxy(&previous);
                return Err(why);
            }
            Ok(aside)
        });
        Ok((next, write))
    }

    pub(super) fn same_draft(&mut self, before: &Self) {
        if before.draft != Draft::of(&before.proxy) {
            self.draft = before.draft.clone();
        }
    }
}

impl FreshSettings {
    pub(super) fn written(&mut self, key: &str, value: &Value) -> Option<Write> {
        if key.starts_with(proxy::PREFIX) { None } else { self.known.keep(key, value) }
    }
}

#[cfg(test)]
mod tests {
    use app_kernel::Preferences;
    use serde_json::{Value as Json, json};

    use super::*;
    use crate::{Desk, tests::source::offer};

    fn desk() -> (tempfile::TempDir, Desk) {
        let folder = tempfile::tempdir().unwrap();
        let kept = Preferences::open(folder.path().join("settings.json")).0;
        (folder, Desk::new(kept))
    }

    #[test]
    fn a_widget_of_an_unverified_plugin_is_not_written() {
        let (_folder, desk) = desk();
        let mut known = Known::default();
        Arc::make_mut(&mut known.facts).widgets = vec![offer("demo/clock#small")];
        let write = known.keep(&desktop::card_key("demo/clock#small"), &Value::Flag(true)).unwrap();
        assert_eq!(write(&desk), Err("conflict".to_owned()));
        assert_eq!(desk.desktop().0, Saved::default());
    }

    #[test]
    fn an_undo_without_a_verified_plugin_writes_nothing() {
        let (_folder, desk) = desk();
        let key = desktop::card_key("demo/clock#small");
        let mut known = Known::default();
        assert!(desktop::store(&mut known.desktop, &key, &Value::Flag(true)));
        let before = known.widgets_before(&key);
        assert!(desktop::store(&mut known.desktop, &key, &Value::Flag(false)));
        let write = known.put_widgets(&key, &before).unwrap();
        assert_eq!(write(&desk), Err("conflict".to_owned()));
        assert_eq!(desk.desktop().0, Saved::default());
        assert!(!known.desktop.cards.has("demo/clock", "small"));
    }

    #[test]
    fn a_switch_keeps_cards_added_elsewhere() {
        let (_folder, desk) = desk();
        let mut known = Known::default();
        let mut elsewhere = Saved::default();
        assert!(desktop::store(&mut elsewhere, &desktop::card_key("demo/clock#small"), &Value::Flag(true)));
        desk.set_desktop(&elsewhere).unwrap();
        let write = known.keep("desktop/on", &Value::Flag(true)).unwrap();
        assert_eq!(write(&desk), Ok(None));
        let saved = desk.desktop().0;
        assert!(saved.settings.on && saved.cards.has("demo/clock", "small"));
    }

    #[test]
    fn keep_reuses_facts_arc_without_cloning() {
        let mut known = Known::default();
        let before = Arc::clone(&known.facts);
        let _write = known.keep("island/shows_text", &Value::Flag(true)).unwrap();
        assert!(Arc::ptr_eq(&known.facts, &before));
        assert!(Arc::strong_count(&known.facts) >= 3);
    }

    #[test]
    fn locked_field_patches_keep_unrelated_and_unknown_fields() {
        let (_folder, desk) = desk();
        desk.kept
            .edit(|parts| {
                parts.insert(
                    "island".to_owned(),
                    json!({
                        "future": {"keep": true},
                        "arrows": false,
                        "layout": {"order": ["a"], "hidden": []},
                        "bar_items": [{"id": "demo#x", "zone": "left", "hidden": false, "in_more": false, "extra": 7}]
                    }),
                );
                parts.insert(
                    "wings".to_owned(),
                    json!({"right": {"on": false, "along": 0.25}, "unknown": 1}),
                );
                Ok(())
            })
            .unwrap();
        let mut known = Known::default();
        assert!(known.keep("island/arrows", &Value::Flag(true)).is_none());
        let owner = desk.save_issues().unwrap().window();
        let edit = crate::desk::island_edit::turn::TurnEdit::begin(
            &owner, &desk.island_snapshot(), crate::TurnField::Arrows, crate::TurnAction::Change(true),
        ).unwrap();
        assert_eq!(edit.save(&desk).id.turn_receipt(), Some(crate::TurnReceipt::Written));
        known.seat_page("demo#p", true, Dock::Right)(&desk).unwrap();
        known.keep("wings/radius", &Value::Number(12.0)).unwrap()(&desk).unwrap();
        known.keep_bar(vec![Placement {
            id: "demo#x".to_owned(),
            zone: app_shell_core::bar::items::Zone::Right,
            hidden: true,
            in_more: false,
        }])(&desk)
        .unwrap();
        let island: Json = desk.kept.get("island").unwrap().unwrap();
        assert_eq!(island["arrows"], true);
        assert_eq!(island["future"]["keep"], true);
        assert_eq!(island["layout"]["order"], json!(["a"]));
        assert_eq!(island["layout"]["hidden"], json!(["demo#p"]));
        assert_eq!(island["layout"]["docks"]["demo#p"], "right");
        assert_eq!(island["bar_items"][0]["extra"], 7);
        assert_eq!(island["bar_items"][0]["hidden"], true);
        let wings: Json = desk.kept.get("wings").unwrap().unwrap();
        assert_eq!(wings["right"]["along"], 0.25);
        assert_eq!(wings["unknown"], 1);
        assert_eq!(wings["radius"], 12.0);
    }

    struct Held(std::sync::Mutex<String>);

    impl crate::ProxyPassword for Held {
        fn is_kept(&self) -> bool {
            true
        }

        fn keep(&self, password: Option<&str>) -> Result<(), String> {
            *self.0.lock().unwrap() = password.unwrap_or_default().to_owned();
            Ok(())
        }
    }

    #[test]
    fn a_new_password_is_not_left_with_the_old_address() {
        let (folder, desk) = desk();
        let held = Arc::new(Held(std::sync::Mutex::new("old".into())));
        desk.passwords_ready(held.clone());
        std::fs::create_dir(folder.path().join("settings.json")).unwrap();
        let (_, write) = Known::default().save_proxy(Some("new".into())).unwrap();
        assert!(write(&desk).is_err());
        assert_eq!(*held.0.lock().unwrap(), "old");
    }
}

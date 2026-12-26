use std::collections::BTreeMap;

use app_kernel::Preferences;
use app_migrate::{legacy, old::Install, widgets};
use app_shell_core::desktop::{old::OldDesktop, settings::Saved};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{old, tastes::DESKTOP};

const KEY: &str = "fuyu-desktop-widgets";
const KEPT: &str = app_shell_settings::OLD_DESKTOP;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    whole: Value,
    came: BTreeMap<String, String>,
    waiting: usize,
}

fn successor(widget: &str, plugin: Option<&str>) -> Option<(String, String)> {
    widgets::owner_of(widget, plugin).map(|(plugin, widget)| (plugin.to_owned(), widget.to_owned()))
}

fn step(old: &mut Kept, now: Option<Saved>, is_new: bool, owner: impl Fn(&str, Option<&str>) -> Option<(String, String)>) -> Option<Saved> {
    let desktop = OldDesktop::deserialize(&old.whole).unwrap_or_default();
    let has_own = now.is_some();
    let mut saved = now.unwrap_or_else(|| Saved { settings: desktop.settings(), ..Saved::default() });
    let before = saved.clone();
    let mut unused = saved.cards.clone();
    let cards = if is_new && has_own { &mut unused } else { &mut saved.cards };
    old.waiting = desktop.bring(cards, &mut old.came, owner);
    if !has_own && desktop.was_used() {
        saved.cards.made = saved.cards.made.max(1);
    }
    (!has_own || saved != before).then_some(saved)
}

fn read(install: &Install) -> Result<Option<Value>, String> {
    let Some(mut keys) = legacy::host_settings(install, &[KEY]).map_err(|error| error.to_string())? else {
        return Ok(None);
    };
    let Some(text) = keys.remove(KEY) else { return Ok(Some(Value::Null)) };
    let whole: Value = serde_json::from_str(&text).map_err(|_| KEY.to_owned())?;
    if !whole.is_object() || OldDesktop::deserialize(&whole).is_err() {
        return Err(KEY.to_owned());
    }
    Ok(Some(whole))
}

fn bring_from(kept: &Preferences, read: impl FnOnce() -> Result<Option<Value>, String>) -> Result<(), String> {
    let known = kept.get::<Kept>(KEPT)?;
    let refresh = |old: &Kept| !old.whole.is_object() && old.came.is_empty();
    let fresh = if known.as_ref().is_none_or(refresh) {
        let Some(whole) = read()? else { return Ok(()) };
        Some(Kept { whole, ..Kept::default() })
    } else {
        None
    };
    kept.edit(|parts| {
        let known = old::part::<Kept>(parts, KEPT)?;
        let is_new = known.is_none();
        let retry = known.as_ref().is_some_and(refresh);
        let Some(mut old) = known.filter(|old| !refresh(old)).or(fresh) else { return Ok(()) };
        let mut now = old::part::<Saved>(parts, DESKTOP)?.map(Saved::cleaned);
        if retry && now == Some(Saved::default()) {
            now = None;
        }
        if now.is_none() {
            old.came.clear();
        }
        if let Some(saved) = step(&mut old, now, is_new || retry, successor) {
            old::put(parts, DESKTOP, &saved)?;
        }
        old::put(parts, KEPT, &old)
    })
}

pub fn bring(kept: Preferences) {
    std::thread::spawn(move || {
        if let Err(error) = bring_from(&kept, || read(&old::current())) {
            log::warn!("the desktop of the old version did not come over: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = r#"{"enabled":true,"opacity":84,"monitorKey":"0,0:2560x1440","widgets":[
        {"id":"world-clock","size":"s","x":2000,"y":32,"appearance":{"material":"glass"}},
        {"id":"battery","size":"s","x":300,"y":32,"appearance":{"image":"a.png"},"config":{"a":1}}]}"#;

    fn open(folder: &std::path::Path) -> Preferences {
        Preferences::open(folder.join("settings.json")).0
    }

    #[test]
    fn everything_old_is_kept_and_a_card_without_a_successor_waits() {
        let folder = tempfile::tempdir().expect("a folder");
        let kept = open(folder.path());
        bring_from(&kept, || Ok(Some(serde_json::from_str(OLD).unwrap()))).expect("brought");
        let saved = kept.get::<Saved>(DESKTOP).expect("read").expect("there");
        assert!(saved.settings.on && saved.cards.items.len() == 1);
        let mut old = kept.get::<Kept>(KEPT).expect("read").expect("there");
        assert_eq!(old.whole, serde_json::from_str::<Value>(OLD).expect("json"));
        assert_eq!((old.waiting, old.came.get("world-clock").map(String::as_str)), (1, Some("1")));
        bring_from(&kept, || panic!("read once")).expect("nothing to do");
        assert_eq!(kept.get::<Saved>(DESKTOP).expect("read"), Some(saved.clone()));
        let now = step(&mut old, Some(saved), false, |widget, _| Some(("@a/devices".into(), widget.into()))).expect("one more");
        assert_eq!((now.cards.items.len(), old.waiting), (2, 0));
        assert_eq!(now.cards.items[1].home.key, "0,0:2560x1440");
    }

    #[test]
    fn a_desktop_that_came_over_before_all_was_kept_is_left_as_it_is() {
        let folder = tempfile::tempdir().expect("a folder");
        let kept = open(folder.path());
        kept.set(DESKTOP, &Saved::default()).expect("kept");
        bring_from(&kept, || Ok(Some(serde_json::from_str(OLD).unwrap()))).expect("brought");
        assert_eq!(kept.get::<Saved>(DESKTOP).expect("read"), Some(Saved::default()));
        let old = kept.get::<Kept>(KEPT).expect("read").expect("there");
        assert_eq!((old.waiting, old.came.len()), (1, 1));
    }

    #[test]
    fn a_failed_read_leaves_no_mark_and_a_repaired_desktop_can_still_come_over() {
        let folder = tempfile::tempdir().unwrap();
        let kept = open(&folder.path().join("new"));
        let install = Install { asked: Some(folder.path().to_string_lossy().into_owned()), ..Install::default() };
        let file = folder.path().join("settings.json");
        std::fs::write(&file, "{").unwrap();
        assert!(bring_from(&kept, || read(&install)).is_err());
        assert_eq!(kept.get::<Kept>(KEPT).unwrap(), None);
        assert_eq!(kept.get::<Saved>(DESKTOP).unwrap(), None);
        let mut document = app_migrate::settings::Document::empty("");
        document.set(KEY, OLD);
        std::fs::write(&file, document.to_bytes().unwrap()).unwrap();
        bring_from(&kept, || read(&install)).unwrap();
        assert_eq!(kept.get::<Saved>(DESKTOP).unwrap().unwrap().cards.items.len(), 1);
    }

    #[test]
    fn the_first_saved_mark_already_has_its_card_and_an_older_split_write_recovers() {
        let folder = tempfile::tempdir().unwrap();
        let kept = open(folder.path());
        let path = folder.path().to_owned();
        kept.on_change(move |part| {
            if part == KEPT {
                assert_eq!(open(&path).get::<Saved>(DESKTOP).unwrap().unwrap().cards.items.len(), 1);
            }
        });
        bring_from(&kept, || Ok(Some(serde_json::from_str(OLD).unwrap()))).unwrap();
        let interrupted = open(&folder.path().join("split"));
        interrupted.set(KEPT, &kept.get::<Kept>(KEPT).unwrap().unwrap()).unwrap();
        bring_from(&interrupted, || panic!("already read")).unwrap();
        assert_eq!(interrupted.get::<Saved>(DESKTOP).unwrap().unwrap().cards.items.len(), 1);
    }
}

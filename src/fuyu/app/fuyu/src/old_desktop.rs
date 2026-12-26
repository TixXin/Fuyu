use std::collections::BTreeMap;

use app_kernel::Preferences;
use app_migrate::widgets;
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
    widgets::owner(widget).or_else(|| plugin.and_then(widgets::owner)).map(|(plugin, widget)| (plugin.to_owned(), widget.to_owned()))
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

fn bring_from(kept: &Preferences, text: impl FnOnce() -> Option<String>) -> Result<(), String> {
    let known = kept.get::<Kept>(KEPT)?;
    let is_new = known.is_none();
    let mut old = known.unwrap_or_else(|| {
        let whole = text().map(|text| serde_json::from_str(&text).unwrap_or(Value::String(text)));
        Kept { whole: whole.unwrap_or_default(), ..Kept::default() }
    });
    let before = old.clone();
    let now = kept.get::<Saved>(DESKTOP)?.map(Saved::cleaned);
    let saved = step(&mut old, now, is_new, successor);
    if is_new || old != before {
        kept.set(KEPT, &old)?;
    }
    saved.map_or(Ok(()), |saved| kept.set(DESKTOP, &saved))
}

pub fn bring(kept: Preferences) {
    std::thread::spawn(move || {
        if let Err(error) = bring_from(&kept, || old::kept(&old::home()?, KEY)) {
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
        bring_from(&kept, || Some(OLD.to_owned())).expect("brought");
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
    fn a_card_from_the_market_is_known_by_its_own_name_or_by_its_plugin() {
        let weather = Some(("@fuyu/weather".to_owned(), "card".to_owned()));
        assert_eq!(successor("@fuyu/weather", Some("@fuyu/weather")), weather);
        assert_eq!(successor("card-of-old", Some("@fuyu/weather")), weather);
        let clock = successor("world-clock-desktop", Some("@fuyu/world-clock"));
        assert_eq!(clock, Some(("@fuyu/world-clock".into(), "world-clock".into())));
        assert_eq!(successor("card", Some("@someone/else")), None);
        assert_eq!(successor("card", None), None);
    }

    #[test]
    fn a_desktop_that_came_over_before_all_was_kept_is_left_as_it_is() {
        let folder = tempfile::tempdir().expect("a folder");
        let kept = open(folder.path());
        kept.set(DESKTOP, &Saved::default()).expect("kept");
        bring_from(&kept, || Some(OLD.to_owned())).expect("brought");
        assert_eq!(kept.get::<Saved>(DESKTOP).expect("read"), Some(Saved::default()));
        let old = kept.get::<Kept>(KEPT).expect("read").expect("there");
        assert_eq!((old.waiting, old.came.len()), (1, 1));
    }

    #[test]
    fn nothing_old_or_nothing_readable_starts_afresh() {
        for (text, whole) in [(None, Value::Null), (Some("not json".to_owned()), Value::String("not json".into()))] {
            let folder = tempfile::tempdir().expect("a folder");
            let kept = open(folder.path());
            bring_from(&kept, || text).expect("brought");
            assert_eq!(kept.get::<Saved>(DESKTOP).expect("read"), Some(Saved::default()));
            assert_eq!(kept.get::<Kept>(KEPT).expect("read").map(|old| old.whole), Some(whole));
        }
    }
}

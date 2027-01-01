use app_kernel::Preferences;
use app_shell_core::{
    arbiter::{form::Preset, notices::{NOTICES, Notices}},
    bar::closed::ClosedBar,
};
use serde_json::{Map, Value, json};

use super::ISLAND;

pub const FIRST_PRESET: Preset = Preset::Balanced;

fn section<'a>(parts: &'a mut Map<String, Value>, name: &str) -> Result<&'a mut Map<String, Value>, String> {
    parts.entry(name).or_insert_with(|| json!({})).as_object_mut()
        .ok_or_else(|| format!("the settings of {name} cannot be understood"))
}

pub fn wear(kept: &Preferences, preset: Preset) -> Result<(), String> {
    let (mut closed, mut notices) = (ClosedBar::default(), Notices::default());
    preset.wear(&mut closed, &mut notices);
    let notices = notices.stored();
    kept.edit(|parts| {
        for name in [ISLAND, NOTICES] {
            if parts.get(name).is_some_and(|value| !value.is_object()) {
                return Err(format!("the settings of {name} cannot be understood"));
            }
        }
        let bar = section(section(parts, ISLAND)?, "closed")?;
        bar.insert("content".into(), json!(closed.content));
        let kept = section(parts, NOTICES)?;
        kept.insert("mode".into(), json!(notices.mode));
        kept.insert("form".into(), json!(notices.form));
        kept.insert("waits".into(), json!(notices.waits));
        kept.insert("missed".into(), json!(notices.missed));
        kept.insert("merges".into(), json!(notices.merges));
        kept.insert("brief".into(), json!(notices.brief));
        kept.insert("tide".into(), json!(notices.tide));
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use app_shell_core::{arbiter::notices::Mode, bar::closed::Content};

    use super::*;
    use crate::{Desk, Source};

    #[test]
    fn a_preset_changes_only_its_own_keys_and_is_recognised_afterwards() {
        let folder = tempfile::tempdir().unwrap();
        let kept = Preferences::open(folder.path().join("settings.json")).0;
        kept.set(ISLAND, &json!({
            "closed": {"items": ["a#clock"], "mark": "glow"},
            "wishes": {"sources_off": [["a", "chat"]]},
            "later": 7,
        })).unwrap();
        kept.set(NOTICES, &json!({"paused": true, "routes": {"a#news": {"mode": "panel"}}})).unwrap();
        let desk = Desk::new(kept.clone());
        for preset in Preset::ALL {
            desk.wear_preset(preset).unwrap();
            let (island, notices) = (desk.island().0, desk.notices().0);
            assert_eq!(Preset::of(&island.closed, &notices), Some(preset));
            assert_eq!(island.closed.items, ["a#clock"]);
            assert!(notices.paused && notices.wishes.sources_off.contains(&("a".into(), "chat".into())));
            assert_eq!(notices.route("a", "news").mode, Some(Mode::Panel));
            assert_eq!(kept.get::<Value>(ISLAND).unwrap().unwrap()["later"], 7);
        }
        let before = desk.island().0.closed.content;
        assert_ne!(before, Content::Fixed);
        kept.set(NOTICES, &json!("odd")).unwrap();
        assert!(desk.wear_preset(Preset::Quiet).is_err());
        assert_eq!(desk.island().0.closed.content, before);
    }
}

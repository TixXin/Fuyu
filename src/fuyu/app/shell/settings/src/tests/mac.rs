use std::path::PathBuf;

use app_kernel::Preferences;
use app_kit::{Lang, form::Value};
use app_shell_core::{
    open::haptic::Strength,
    settings::{IslandSettings, Language, LookSettings},
};
use gpui::{Role, TestAppContext};

use super::{
    lock,
    source::{Said, Told, facts},
    window::{has, press, show, wait},
};
use crate::{
    Desk, Facts, MacSettings, Source, Target, mac,
    pages::{self, CHANGED, Now},
    proxy::{Draft, Proxy},
};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "fuyu-settings-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("temp folder");
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Fixture {
    island: IslandSettings,
    look: LookSettings,
    proxy: Proxy,
    draft: Draft,
    facts: Facts,
}

impl Fixture {
    fn new() -> Self {
        Self {
            island: IslandSettings::default(),
            look: LookSettings::default(),
            proxy: Proxy::default(),
            draft: Draft::default(),
            facts: facts(),
        }
    }

    fn now<'a>(&'a self, mac_settings: &'a MacSettings, is_mac: bool, lang: Lang) -> Now<'a> {
        Now {
            island: &self.island,
            look: &self.look,
            language: Language::default(),
            mac: mac_settings,
            is_mac,
            proxy: &self.proxy,
            draft: &self.draft,
            facts: &self.facts,
            first: None,
            lang,
        }
    }
}

#[test]
fn mac_settings_round_trip_through_the_desk_and_test_source() {
    let folder = Folder::new("mac-round-trip");
    let (kept, _) = Preferences::open(folder.0.join("settings.json"));
    let desk = Desk::new(kept);
    let usual = MacSettings::default();
    assert!(!usual.hover_haptic);
    assert_eq!(usual.hover_haptic_strength, Strength::Light);
    assert_eq!(desk.mac(), (usual, None));
    let changed = MacSettings {
        hover_haptic: true,
        hover_haptic_strength: Strength::Strong,
    };
    desk.set_mac(&changed).expect("saved");
    assert_eq!(desk.mac(), (changed, None));

    let told = Told::default();
    told.set_mac(&changed).expect("recorded");
    assert_eq!(told.take(), [Said::Mac(changed)]);
    assert_eq!(told.mac(), (changed, None));
}

#[test]
fn hover_haptic_rows_show_and_search_only_on_mac() {
    let fixture = Fixture::new();
    let motion = pages::find("motion").expect("motion page");

    let off = MacSettings::default();
    let mac_off = fixture.now(&off, true, Lang::En);
    let fields_off: Vec<_> = motion
        .sections(&mac_off)
        .into_iter()
        .flat_map(|section| section.fields)
        .collect();
    assert!(fields_off.iter().any(|field| field.key == "mac/hover_haptic"));
    assert!(
        !fields_off
            .iter()
            .any(|field| field.key == "mac/hover_haptic_strength")
    );

    let on = MacSettings {
        hover_haptic: true,
        hover_haptic_strength: Strength::Medium,
    };
    let mac_on = fixture.now(&on, true, Lang::En);
    let fields_on: Vec<_> = motion
        .sections(&mac_on)
        .into_iter()
        .flat_map(|section| section.fields)
        .collect();
    assert!(
        fields_on
            .iter()
            .any(|field| field.key == "mac/hover_haptic_strength")
    );
    for field in &fields_on {
        assert!(field.title.is_ascii() && field.help.is_ascii(), "{}", field.key);
    }
    let mac_on_zh = fixture.now(&on, true, Lang::Zh);
    for field in motion.sections(&mac_on_zh).into_iter().flat_map(|section| section.fields) {
        assert!(
            !field.title.is_ascii() && (field.help.is_empty() || !field.help.is_ascii()),
            "{}",
            field.key
        );
    }

    let win_on = fixture.now(&on, false, Lang::En);
    let win_fields: Vec<_> = pages::all()
        .flat_map(|page| page.sections(&win_on))
        .flat_map(|section| section.fields)
        .collect();
    assert!(
        !win_fields
            .iter()
            .any(|field| field.key.starts_with(mac::PREFIX))
    );

    let mut stored = MacSettings::default();
    assert!(mac::store(&mut stored, "mac/hover_haptic", &Value::Flag(true)));
    assert!(mac::store(
        &mut stored,
        "mac/hover_haptic_strength",
        &Value::Text("strong".into()),
    ));
    assert!(!mac::store(
        &mut stored,
        "mac/hover_haptic_strength",
        &Value::Text("heavy".into()),
    ));
    assert_eq!(stored.hover_haptic_strength, Strength::Strong);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn turning_on_hover_haptic_reveals_its_strength_and_lists_both_as_changed(
    cx: &mut TestAppContext,
) {
    let (told, shown, cx) = show(cx, Target::Page("motion"), 980.0);
    assert!(has(cx, "Trackpad haptic on island hover"));
    assert!(!has(cx, "Haptic strength"));
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("轻震");
    wait(cx);
    assert!(!shown.read_with(cx, |shown, _| shown.hits.is_empty()));
    cx.simulate_keystrokes("escape");
    press(cx, Role::Switch, "Trackpad haptic on island hover");
    assert!(has(cx, "Haptic strength"));
    press(cx, Role::RadioButton, "Strong");
    assert_eq!(
        *lock(&told.mac),
        MacSettings {
            hover_haptic: true,
            hover_haptic_strength: Strength::Strong,
        }
    );
    press(cx, Role::Tab, "Changed by me");
    let _ = CHANGED;
    assert!(has(cx, "Trackpad haptic on island hover"));
    assert!(has(cx, "Haptic strength"));
}

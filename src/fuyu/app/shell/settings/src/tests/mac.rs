use std::path::PathBuf;

use app_kernel::Preferences;
use app_kit::{Lang, form::Value};
use app_shell_core::{
    open::haptic::Strength,
    settings::{IslandSettings, Language, LookSettings},
    desktop::settings::Saved,
    tray::TraySettings,
};
#[cfg(target_os = "macos")]
use gpui::{Role, TestAppContext, px, size};

#[cfg(target_os = "macos")]
use super::{
    lock,
    screen::{has, press, show, wait},
};
use super::source::{Said, Told, facts};
#[cfg(target_os = "macos")]
use crate::{Target, pages::CHANGED};
use crate::{
    Desk, Facts, MacSettings, Source, mac,
    pages::{self, Now},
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
    desktop: Saved,
    tray: TraySettings,
    wings: app_shell_core::wing::WingSettings,
    proxy: Proxy,
    draft: Draft,
    facts: Facts,
}

impl Fixture {
    fn new() -> Self {
        Self {
            island: IslandSettings::default(),
            look: LookSettings::default(),
            desktop: Saved::default(),
            tray: TraySettings::default(),
            wings: app_shell_core::wing::WingSettings::default(),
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
            desktop: &self.desktop,
            tray: &self.tray,
            tray_cards: &[],
            wings: &self.wings,
            mac: mac_settings,
            is_mac,
            proxy: &self.proxy,
            draft: &self.draft,
            facts: &self.facts,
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
        ..MacSettings::default()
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
    let opening = pages::find("opening").expect("opening page");

    let off = MacSettings::default();
    let mac_off = fixture.now(&off, true, Lang::En);
    let fields_off: Vec<_> = opening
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
        ..MacSettings::default()
    };
    let mac_on = fixture.now(&on, true, Lang::En);
    let fields_on: Vec<_> = opening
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
    for field in opening.sections(&mac_on_zh).into_iter().flat_map(|section| section.fields) {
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
    let (told, shown, cx) = show(cx, Target::Field { page: "opening", plugin: None, key: "mac/hover_haptic".into() }, 980.0);
    cx.simulate_resize(size(px(1200.0), px(1800.0)));
    assert!(has(cx, "Trackpad haptic on island hover"));
    assert!(!has(cx, "Haptic strength"));
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("轻震");
    wait(cx);
    assert!(!shown.update(cx, |shown, _| shown.capture_found("轻震").is_empty()));
    cx.simulate_keystrokes("escape");
    press(cx, Role::Switch, "Trackpad haptic on island hover");
    assert!(has(cx, "Haptic strength"));
    press(cx, Role::RadioButton, "Strong");
    assert_eq!(
        *lock(&told.mac),
        MacSettings {
            hover_haptic: true,
            hover_haptic_strength: Strength::Strong,
            ..MacSettings::default()
        }
    );
    press(cx, Role::Tab, "Home");
    press(cx, Role::Tab, "Changed by me");
    assert_eq!(shown.read_with(cx, |shown, _| shown.shown_page()), CHANGED);
    assert!(has(cx, "Trackpad haptic on island hover"));
    assert!(has(cx, "Haptic strength"));
}

#[test]
fn corrupted_or_unknown_mac_fields_fall_back_individually_without_losing_valid_ones() {
    let read = |name: &str, part: &str| {
        let folder = Folder::new(name);
        let path = folder.0.join("settings.json");
        std::fs::write(&path, format!(r#"{{"mac":{part}}}"#)).expect("seed");
        let (kept, trouble) = Preferences::open(path);
        assert_eq!(trouble, None);
        Desk::new(kept).mac()
    };
    let usual = MacSettings::default();

    let (bad_strength, trouble) = read(
        "mac-bad-strength",
        r#"{"hover_haptic":true,"hover_haptic_strength":"heavy"}"#,
    );
    assert_eq!(
        bad_strength,
        MacSettings {
            hover_haptic: true,
            ..usual
        }
    );
    assert_eq!(trouble.as_deref(), Some("mac: hover_haptic_strength"));

    let (bad_number, trouble) = read(
        "mac-bad-number",
        r#"{"space_sweep":false,"space_number":"yes"}"#,
    );
    assert_eq!(
        bad_number,
        MacSettings {
            space_sweep: false,
            ..usual
        }
    );
    assert_eq!(trouble.as_deref(), Some("mac: space_number"));

    let (bad_flags, trouble) = read(
        "mac-bad-flags",
        r#"{"hover_haptic":"yes","hover_haptic_strength":"strong","space_sweep":null,"extra":1}"#,
    );
    assert_eq!(
        bad_flags,
        MacSettings {
            hover_haptic_strength: Strength::Strong,
            ..usual
        }
    );
    assert!(trouble.is_some());

    let (odd, trouble) = read("mac-not-an-object", "123");
    assert_eq!(odd, usual);
    assert!(trouble.is_some());
}

#[test]
fn space_switch_settings_default_on_for_mac_off_elsewhere_and_show_only_on_mac() {
    let mac_default = MacSettings::for_system(true);
    assert!(mac_default.space_sweep && mac_default.space_number);
    let other_default = MacSettings::for_system(false);
    assert!(!other_default.space_sweep && !other_default.space_number);

    let parsed: MacSettings = serde_json::from_str(r#"{"hover_haptic":true}"#).expect("json");
    assert_eq!(parsed.space_sweep, cfg!(target_os = "macos"));
    assert_eq!(parsed.space_number, cfg!(target_os = "macos"));

    let fixture = Fixture::new();
    let motion = pages::find("motion").expect("motion page");
    let mac_now = fixture.now(&mac_default, true, Lang::En);
    let fields: Vec<_> = motion
        .sections(&mac_now)
        .into_iter()
        .flat_map(|section| section.fields)
        .collect();
    assert!(fields.iter().any(|field| field.key == "mac/space_sweep"));
    assert!(fields.iter().any(|field| field.key == "mac/space_number"));
    for field in fields.iter().filter(|field| field.key.starts_with(mac::PREFIX)) {
        assert!(field.title.is_ascii() && field.help.is_ascii(), "{}", field.key);
    }
    let mac_zh = fixture.now(&mac_default, true, Lang::Zh);
    for field in motion
        .sections(&mac_zh)
        .into_iter()
        .flat_map(|section| section.fields)
        .filter(|field| field.key.starts_with(mac::PREFIX))
    {
        assert!(!field.title.is_ascii() && !field.help.is_ascii(), "{}", field.key);
    }

    let win_now = fixture.now(&mac_default, false, Lang::En);
    let win_fields: Vec<_> = motion
        .sections(&win_now)
        .into_iter()
        .flat_map(|section| section.fields)
        .collect();
    assert!(
        !win_fields
            .iter()
            .any(|field| field.key.starts_with(mac::PREFIX))
    );

    let mut stored = mac_default;
    assert!(mac::store(&mut stored, "mac/space_sweep", &Value::Flag(false)));
    assert!(mac::store(&mut stored, "mac/space_number", &Value::Flag(false)));
    assert!(!stored.space_sweep && !stored.space_number);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn motion_page_exposes_and_searches_desktop_switch_toggles(cx: &mut TestAppContext) {
    let (told, shown, cx) = show(cx, Target::Page("motion"), 980.0);
    cx.simulate_resize(size(px(980.0), px(1400.0)));
    assert!(has(cx, "Notch light sweep on desktop switch"));
    assert!(has(cx, "Show the desktop number on switch"));
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("切换桌面");
    wait(cx);
    assert!(!shown.update(cx, |shown, _| shown.capture_found("切换桌面").is_empty()));
    cx.simulate_keystrokes("escape");
    press(cx, Role::Switch, "Notch light sweep on desktop switch");
    press(cx, Role::Switch, "Show the desktop number on switch");
    assert!(!lock(&told.mac).space_sweep);
    assert!(!lock(&told.mac).space_number);
}

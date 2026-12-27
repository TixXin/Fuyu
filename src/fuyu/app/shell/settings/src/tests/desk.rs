use app_kernel::Preferences;
use app_shell_core::{open::collapse::Trigger, settings::IslandSettings};
use serde_json::{Value, json};

use crate::{Desk, Source};

#[test]
fn settings_from_a_newer_version_are_used_and_kept_as_far_as_they_are_understood() {
    let folder = std::env::temp_dir().join(format!("fuyu-desk-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("settings.json");
    let newer = json!({ "island": {
        "trigger": "gaze",
        "corner_radius": 30.0,
        "aura": { "strength": 2 },
        "tuck": { "lip_width": 160.0, "aura": true },
    } });
    std::fs::write(&path, newer.to_string()).unwrap();
    let desk = Desk::new(Preferences::open(path.clone()).0);
    let kept = || -> Value { serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap() };

    let (island, trouble) = desk.island();
    assert_eq!(trouble.as_deref(), Some("island: trigger"));
    let usual = IslandSettings::default();
    assert_eq!(island.trigger, usual.trigger);
    assert_eq!((island.corner_radius, island.tuck.lip_width), (30.0, 160.0));

    let arrows = IslandSettings {
        arrows: !island.arrows,
        ..island
    };
    assert_eq!(desk.set_island(&arrows), Ok(None));
    let now = &kept()["island"];
    assert_eq!(now["arrows"], json!(arrows.arrows));
    assert_eq!(now["trigger"], "gaze");
    assert_eq!(now["aura"], newer["island"]["aura"]);
    assert_eq!(now["tuck"]["aura"], true);

    let clicks = IslandSettings {
        trigger: Trigger::Click,
        ..arrows
    };
    let aside = desk.set_island(&clicks).unwrap().unwrap();
    let before: Value = serde_json::from_slice(&std::fs::read(aside).unwrap()).unwrap();
    assert_eq!(before["island"]["trigger"], "gaze");
    assert_eq!(kept()["island"]["trigger"], json!(Trigger::Click));
    assert_eq!(desk.island(), (clicks, None));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn pausing_keeps_fullscreen_rules_and_restoring_one_source_survives_reopening() {
    use app_shell_core::arbiter::{attention::Demotion, notices::{Mode, Notices, Route}};

    let folder = std::env::temp_dir().join(format!("fuyu-notices-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("settings.json");
    let open = || Desk::new(Preferences::open(path.clone()).0);
    let desk = open();
    let before = desk.island().0.scenes.quiet_in_fullscreen;
    let mut notices = Notices { mode: Mode::Panel, ..Notices::default() };
    notices.wishes.order = vec!["a".into(), "b".into()];
    notices.set_source("a", "chat", Some(true));
    notices.set_source("b", "chat", Some(false));
    notices.routes.insert("a#chat".into(), Route { glow: true, ..Route::default() });
    desk.set_notices(&notices).unwrap();
    desk.toggle_notices().unwrap();
    let demotion = Demotion { at: 123.0, dismissals: 3 };
    desk.remember_demotion("a", demotion).unwrap();
    desk.remember_demotion("b", demotion).unwrap();
    open().restore_notice("a").unwrap();
    let again = open();
    notices.paused = true;
    assert_eq!(again.notices(), (notices, None));
    assert_eq!(again.island().0.scenes.quiet_in_fullscreen, before);
    assert_eq!(again.notice_demotions(), [("b".to_owned(), demotion)].into());
    std::fs::remove_dir_all(folder).unwrap();
}

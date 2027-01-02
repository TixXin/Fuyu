use std::sync::Arc;

use app_system_machine::secrets::{MemoryVault, Vault};
use app_system_net::ProxySettings;

use super::*;
use app_shell_core::settings::Language;

fn profile() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join(".fuyu")).unwrap();
    std::fs::write(folder.path().join(".fuyu").join("todos.json"), "{}").unwrap();
    folder
}

#[test]
fn a_build_for_development_never_finds_the_data_of_the_installed_fuyu() {
    let mine = profile();
    let read = |name: &str| {
        (name != OLD && name != "FUYU_HOME").then(|| mine.path().as_os_str().to_owned())
    };
    assert!(install(false, read, Some(mine.path())).home().is_none());
    assert_eq!(
        install(true, read, None).home(),
        Some(mine.path().join(".fuyu"))
    );
}

#[test]
fn the_old_board_is_read_out_of_the_old_settings() {
    let home = tempfile::tempdir().unwrap();
    assert_eq!(kept(home.path(), BOARD), None);
    let written = r#"{"app":"fuyu","version":1,"keys":{"fuyu-custom-panels":"{}"}}"#;
    std::fs::write(home.path().join(settings::FILE), written).unwrap();
    assert_eq!(kept(home.path(), BOARD).as_deref(), Some("{}"));
}

struct Safe {
    vault: Arc<MemoryVault>,
    keys: legacy::Keys,
    folder: tempfile::TempDir,
}

const WITH_ACCOUNT: &str = r#"{"mode":"manual","scheme":"http","host":"proxy.corp","port":8080,"username":"me","bypass":"*.corp"}"#;

fn safe(text: &str) -> (Safe, Preferences) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join(PROXY_FILE), text).unwrap();
    let vault = Arc::new(MemoryVault::new(100, true));
    let new = Secrets::new(vault.clone(), folder.path(), "test.", Arc::new(|_| {}));
    let keys = legacy::Keys {
        old: vault.clone(),
        new,
        space: "test.".into(),
    };
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    (
        Safe {
            vault,
            keys,
            folder,
        },
        kept,
    )
}

#[test]
fn the_old_proxy_comes_over_once_with_its_password() {
    let (safe, kept) = safe(WITH_ACCOUNT);
    safe.vault
        .write("test.network-proxy", "proxy", "made up")
        .unwrap();
    let bring = || bring_proxy(&kept, safe.folder.path(), Some(&safe.keys), true);
    bring().unwrap();
    let proxy: Proxy = kept.get(PROXY).unwrap().unwrap();
    let ProxySettings::Manual { url, bypass } = crate::proxy::route(&proxy, Some(&safe.keys.new))
    else {
        panic!()
    };
    assert_eq!(
        (url.as_str(), bypass.as_str()),
        ("http://me:made%20up@proxy.corp:8080", "*.corp")
    );
    assert_eq!(
        std::fs::read_to_string(safe.folder.path().join(PROXY_FILE)).unwrap(),
        WITH_ACCOUNT
    );
    assert_eq!(
        safe.vault
            .read("test.network-proxy", "proxy")
            .unwrap()
            .as_deref(),
        Some("made up")
    );
    safe.keys.new.remove(OWNER, NAME).unwrap();
    kept.set(PROXY, &Proxy::default()).unwrap();
    bring().unwrap();
    assert_eq!(kept.get::<Proxy>(PROXY).unwrap(), Some(Proxy::default()));
    assert!(safe.keys.new.list(OWNER, None).unwrap().is_empty());
}

#[test]
fn a_proxy_chosen_here_stays_and_a_password_not_read_is_tried_again() {
    let (safe, kept) = safe(WITH_ACCOUNT);
    assert!(bring_proxy(&kept, safe.folder.path(), None, true).is_err());
    assert_eq!(
        kept.get::<Proxy>(PROXY).unwrap().unwrap().host,
        "proxy.corp"
    );
    safe.vault
        .write("test.network-proxy", "proxy", "made up")
        .unwrap();
    bring_proxy(&kept, safe.folder.path(), Some(&safe.keys), true).unwrap();
    assert_eq!(safe.keys.new.get(OWNER, None, NAME).unwrap(), "made up");

    let (safe, kept) = self::safe(WITH_ACCOUNT);
    safe.vault
        .write("test.network-proxy", "proxy", "made up")
        .unwrap();
    let mine = Proxy {
        host: "mine".into(),
        ..Proxy::default()
    };
    kept.set(PROXY, &mine).unwrap();
    bring_proxy(&kept, safe.folder.path(), Some(&safe.keys), true).unwrap();
    assert_eq!(kept.get::<Proxy>(PROXY).unwrap(), Some(mine));
    assert!(safe.keys.new.list(OWNER, None).unwrap().is_empty());

    let (safe, kept) = self::safe("{");
    assert!(bring_proxy(&kept, safe.folder.path(), Some(&safe.keys), true).is_err());
    assert_eq!(kept.get::<Proxy>(PROXY).unwrap(), None);
}

#[test]
fn page_keys_fill_only_what_is_still_as_usual_and_only_when_they_make_sense() {
    let usual = IslandSettings::default();
    let old = PageKeys {
        next: Some("ctrl + pagedown".into()),
        previous: Some("Alt+Tab".into()),
        digits: Some("ctrl+alt".into()),
    };
    let got = with_page_keys(&usual, &old);
    assert_eq!(
        (
            got.next.as_str(),
            got.previous.as_str(),
            got.digits.as_str()
        ),
        ("Ctrl+PageDown", usual.previous.as_str(), "Ctrl+Alt")
    );
    let mine = IslandSettings {
        next: "F6".into(),
        digits: "Ctrl".into(),
        ..IslandSettings::default()
    };
    let got = with_page_keys(&mine, &old);
    assert_eq!((got.next.as_str(), got.digits.as_str()), ("F6", "Ctrl"));
}

#[test]
fn page_keys_are_brought_once() {
    let folder = tempfile::tempdir().unwrap();
    let (kept, _) = Preferences::open(folder.path().join("settings.json"));
    let old = PageKeys {
        next: Some("F6".into()),
        ..PageKeys::default()
    };
    assert_eq!(keep_page_keys(&kept, &old), Ok(true));
    assert_eq!(
        kept.get::<IslandSettings>(ISLAND).unwrap().unwrap().next,
        "F6"
    );
    assert_eq!(kept.get::<bool>(PAGE_KEYS), Ok(Some(true)));
}

#[test]
fn a_whole_old_island_comes_over_once_and_leaves_what_was_chosen_here() {
    let computer = profile();
    let mut old: Value = serde_json::from_str(r##"{
        "expandTrigger": "click", "previewLayout": "dual", "previewAutoExpandMs": 1000, "hoverExpandDelayMs": 300, "hoverCollapseDelayMs": 400, "hoverTakesKeyboard": true,
        "shelfExpandOnDrop": false, "collapseMode": "outside", "pageCollapseModes": { "todo": "manual", "music": "leave" },
        "panelWidth": 960, "maxPanelHeight": 520, "pageSizes": { "shelf": { "width": 640, "height": 400 } }, "sharePageSize": true,
        "islandCornerRadius": 32, "collapsedHeightPreset": "tall", "collapsedWidthMode": "fixed", "collapsedWidthExtra": 40,
        "collapsedFixedWidth": 600, "collapsedStripPercent": 70, "collapsedOverflowMore": false,
        "showTitle": true, "showCollapsedText": false, "collapsedTextAlign": "center", "expandStartPage": "fixed",
        "expandStartPageId": "calendar", "hoverSwitchPage": true, "hoverSwitchDelayMs": 200, "wheelSwitchPage": true,
        "panelWheelSwitchModifiers": "Ctrl", "pageArrows": false, "pageArrowKeys": false, "pageSwipe": false, "islandMonitor": "cursor",
        "islandMotion": "none", "islandBounce": "bouncy", "islandMotionSpeed": 1.5, "autoTuck": true, "autoTuckSeconds": 45,
        "autoTuckRetract": false, "autoTuckRetractDelayMs": 800, "revealOnMessage": false, "tuckedHoverAction": "expand",
        "tuckedHoverDelayMs": 250, "tuckStyle": "line", "tuckLipHeight": 6, "tuckLipWidth": 160, "maximizedAutoTuck": true,
        "tuckScenesKept": ["browser"], 
        "gameModeApps": [{ "process": "game.exe", "name": "Game", "action": "both", "onlyWhenFilled": true }],
        "notFullscreenApps": [{ "process": "video.exe", "name": "Video" }],
        "themeMode": "light", "lightBackgroundColor": "#ffffff", "lightInkColor": "#111111", "accentMode": "pick",
        "accentColor": "#ff8800", "fontFamily": "installed", "installedFontName": "Inter", "fontScale": 110
    }"##).unwrap();
    old["gameDoNotDisturb"] = cfg!(target_os = "macos").into();
    let pages = serde_json::json!({ "order": ["music", "todo"], "hidden": ["timer"], "names": { "todo": "Today" }, "placement": { "music": "left" } });
    let written = serde_json::json!({ "app": "fuyu", "version": 1, "keys": { "fuyu-settings": old.to_string(), "fuyu-island-pages": pages.to_string(), "fuyu-locale": "en" } });
    std::fs::write(
        computer.path().join(".fuyu").join(settings::FILE),
        written.to_string(),
    )
    .unwrap();
    let read = |name: &str| (name == OLD).then(|| computer.path().as_os_str().to_owned());
    let old_install = install(false, read, None);
    let folder = tempfile::tempdir().unwrap();
    let (kept, _) = Preferences::open(folder.path().join("settings.json"));
    let mine = IslandSettings {
        close_delay_ms: 900.0,
        collapsed_scale: 1.2,
        margin_y: 16.0,
        ..IslandSettings::default()
    };
    kept.set(ISLAND, &mine).unwrap();

    assert!(bring_from(&kept, &old_install).is_empty());

    let island: IslandSettings = kept.get(ISLAND).unwrap().unwrap();
    assert_eq!(
        island.clone().cleaned(),
        island,
        "nothing lands outside what the island allows"
    );
    let expected: IslandSettings = serde_json::from_value(serde_json::json!({
        "scenes": {
            "quiet_in_fullscreen": cfg!(target_os = "macos"), "when_idle": true,
            "tucks_in": ["fullscreen", "maximized", "apps"], "kept": ["browser"],
            "apps": [{"process": "game.exe", "name": "Game", "action": "both", "only_when_filled": true}],
            "never_fullscreen": [{"process": "video.exe", "name": "Video"}]
        },
        "layout": {
            "order": ["@fuyu/music#main", "@fuyu/todos#main"], "hidden": ["@fuyu/timer#main"],
            "names": {"@fuyu/todos#main": "Today"}, "docks": {"@fuyu/music#main": "left"}
        },
        "motion": {"preset": "still", "bounce": "bouncy", "speed": 1.5},
        "tuck": {
            "idle_seconds": 45, "retracts": false, "retract_delay_ms": 800, "shows_messages": false,
            "touched": "opens", "touch_delay_ms": 250, "style": "line", "lip_height": 6, "lip_width": 160
        },
        "trigger": "click", "peek": {"layout": "dual"}, "peek_auto_expand_ms": 1000,
        "open_delay_ms": 300, "close_delay_ms": mine.close_delay_ms, "hover_takes_keyboard": true,
        "opens_for_files": false, "collapse": "outside",
        "collapse_by_page": {"@fuyu/todos#main": "manual", "@fuyu/music#main": "leave"},
        "panel": {"width": 960, "height": 520}, "same_size_everywhere": true,
        "page_sizes": {"@fuyu/file-shelf#main": {"width": 640, "height": 400}},
        "corner_radius": 32, "bar_height": 44, "bar_mode": "fixed", "bar_width_extra": 40,
        "bar_fixed_width": 600, "bar_strip_percent": 70, "shows_more": false,
        "shows_name": true, "shows_text": false, "text_align": "center",
        "start": "fixed", "fixed_page": "@fuyu/calendar#main", "hover_switch": true,
        "hover_switch_delay_ms": 200, "wheel_switch": true, "wheel_modifier": "ctrl",
        "arrows": false, "arrow_keys": false, "swipe": false, "screen": "cursor",
        "collapsed_scale": mine.collapsed_scale, "margin_y": mine.margin_y
    })).unwrap();
    assert_eq!(island, expected);
    assert_eq!(island.close_delay_ms, 900.0);
    assert_eq!(island.fixed_page.as_deref(), Some("@fuyu/calendar#main"));
    assert_eq!(
        island.layout.order,
        ["@fuyu/music#main", "@fuyu/todos#main"]
    );
    assert_eq!(
        (
            island.scenes.tucks_in.len(),
            island.scenes.apps.len(),
            island.scenes.never_fullscreen.len()
        ),
        (3, 1, 1)
    );
    let look: LookSettings = kept.get(LOOK).unwrap().unwrap();
    assert_eq!(
        (look.accent, look.base, look.ink),
        (Some(0xff_8800), Some(0xff_ffff), Some(0x11_1111))
    );
    assert_eq!(
        (look.font.as_deref(), look.font_scale),
        (Some("Inter"), 1.1)
    );
    assert_eq!(
        kept.get::<Language>(LANGUAGE),
        Ok(Some(Language::English))
    );

    kept.set(ISLAND, &IslandSettings::default()).unwrap();
    assert!(bring_from(&kept, &old_install).is_empty());
    assert_eq!(
        kept.get::<IslandSettings>(ISLAND).unwrap().unwrap(),
        IslandSettings::default()
    );
}

#[cfg(target_os = "macos")]
#[test]
fn the_trackpad_tap_and_the_desktop_switch_come_over_from_the_old_settings() {
    use app_shell_core::open::haptic::Strength;
    use app_shell_settings::MacSettings;
    let computer = profile();
    let old = serde_json::json!({
        "hoverHaptic": true, "hoverHapticStrength": "strong",
        "notchRingSpaceSwitch": false, "notchRingSpaceNumber": false,
    });
    let written = serde_json::json!({ "app": "fuyu", "version": 1, "keys": { "fuyu-settings": old.to_string() } });
    std::fs::write(computer.path().join(".fuyu").join(settings::FILE), written.to_string()).unwrap();
    let read = |name: &str| (name == OLD).then(|| computer.path().as_os_str().to_owned());
    let folder = tempfile::tempdir().unwrap();
    let (kept, _) = Preferences::open(folder.path().join("settings.json"));

    assert!(bring_from(&kept, &install(false, read, None)).is_empty());

    assert_eq!(
        kept.get::<MacSettings>(MAC).unwrap(),
        Some(MacSettings { hover_haptic: true, hover_haptic_strength: Strength::Strong, space_sweep: false, space_number: false })
    );
}

#[test]
fn the_language_chosen_here_stays_and_none_is_written_for_one_never_chosen() {
    let folder = tempfile::tempdir().unwrap();
    let (kept, _) = Preferences::open(folder.path().join("settings.json"));
    kept.edit(|parts| keep_language(parts, None)).unwrap();
    assert_eq!(kept.get::<Language>(LANGUAGE), Ok(None));
    kept.edit(|parts| keep_language(parts, Some("chinese"))).unwrap();
    assert_eq!(
        kept.get::<Language>(LANGUAGE),
        Ok(Some(Language::Chinese))
    );
    kept.edit(|parts| keep_language(parts, Some("english"))).unwrap();
    assert_eq!(
        kept.get::<Language>(LANGUAGE),
        Ok(Some(Language::Chinese))
    );
}

#[test]
fn a_folder_of_your_own_stands_in_for_the_old_data() {
    let (mine, other) = (profile(), profile());
    let read = |name: &str| {
        Some(
            if name == OLD { &other } else { &mine }
                .path()
                .as_os_str()
                .to_owned(),
        )
    };
    assert_eq!(
        install(false, read, None).home(),
        Some(other.path().join(".fuyu"))
    );
}

#[test]
fn migration_listeners_see_the_whole_group_and_a_user_edit_survives() {
    let folder = tempfile::tempdir().unwrap();
    let (kept, _) = Preferences::open(folder.path().join("settings.json"));
    let weak = Arc::new(kept.clone());
    let listener = Arc::downgrade(&weak);
    kept.on_change(move |name| {
        if name == LANGUAGE {
            let mine = listener.upgrade().unwrap();
            let mut settings = mine.get::<IslandSettings>(ISLAND).unwrap().expect("same write");
            assert_eq!(settings.close_delay_ms, 400.0);
            settings.close_delay_ms = 900.0;
            mine.set(ISLAND, &settings).unwrap();
        }
    });
    let mut old = Island { language: Some("english"), ..Island::default() };
    old.island.insert("close_delay_ms".into(), serde_json::json!(400.0));
    keep_island(&kept, &old).unwrap();
    assert_eq!(kept.get::<IslandSettings>(ISLAND).unwrap().unwrap().close_delay_ms, 900.0);
}

#[test]
fn only_a_group_with_damaged_json_waits_for_another_start() {
    let computer = profile();
    let read = |name: &str| (name == OLD).then(|| computer.path().as_os_str().to_owned());
    let install = install(false, read, None);
    let folder = tempfile::tempdir().unwrap();
    let (kept, _) = Preferences::open(folder.path().join("settings.json"));
    let file = computer.path().join(".fuyu").join(settings::FILE);
    let mut document = settings::Document::empty("");
    document.set("fuyu-settings", "{");
    document.set("fuyu-side-docks", "[");
    std::fs::write(&file, document.to_bytes().unwrap()).unwrap();
    assert_eq!(bring_from(&kept, &install), [PAGE_KEYS, ISLAND_SETTINGS, WINGS_BROUGHT]);
    for mark in [PAGE_KEYS, ISLAND_SETTINGS, WINGS_BROUGHT] {
        assert_eq!(kept.get::<bool>(mark).unwrap(), None);
    }
    document.set("fuyu-settings", r#"{"pageNextShortcut":"F6"}"#);
    std::fs::write(&file, document.to_bytes().unwrap()).unwrap();
    assert_eq!(bring_from(&kept, &install), [WINGS_BROUGHT]);
    assert_eq!(kept.get::<IslandSettings>(ISLAND).unwrap().unwrap().next, "F6");
    document.set("fuyu-side-docks", r#"{"version":1,"drawerWidth":420}"#);
    std::fs::write(file, document.to_bytes().unwrap()).unwrap();
    assert!(bring_from(&kept, &install).is_empty());
    assert_eq!(kept.get::<bool>(WINGS_BROUGHT).unwrap(), Some(true));
}

#[test]
fn fill_merges_peek_and_preserves_unknown_fields() {
    let mut parts = Map::new();
    parts.insert(
        ISLAND.to_owned(),
        serde_json::json!({
            "future_key": "keep",
            "close_delay_ms": 0,
            "trigger": "click",
            "motion": { "future_motion": 1 },
            "peek": { "wider": 60, "future_peek": true, "layout": "dual" },
        }),
    );
    let old = serde_json::json!({
        "trigger": "hover",
        "close_delay_ms": 400.0,
        "motion": { "speed": 1.0 },
        "peek": { "empty": "summary", "layout": "single", "order": ["@fuyu/music#main"] },
    });
    fill::<IslandSettings>(&mut parts, ISLAND, old.as_object().unwrap()).unwrap();
    assert_eq!(
        parts[ISLAND],
        serde_json::json!({
            "future_key": "keep",
            "close_delay_ms": 400.0,
            "trigger": "click",
            "motion": { "future_motion": 1, "speed": 1.0 },
            "peek": { "wider": 60, "future_peek": true, "layout": "dual", "empty": "summary", "order": ["@fuyu/music#main"] },
        })
    );
    let before = parts.clone();
    let bad = serde_json::json!({ "next": 5 });
    assert!(fill::<IslandSettings>(&mut parts, ISLAND, bad.as_object().unwrap()).is_err());
    assert_eq!(parts, before);
}

#[test]
fn before_display_skips_language_when_island_settings_were_brought() {
    let computer = profile();
    let mut document = settings::Document::empty("");
    document.set("fuyu-locale", "en");
    std::fs::write(computer.path().join(".fuyu").join(settings::FILE), document.to_bytes().unwrap()).unwrap();
    let read = |name: &str| (name == OLD).then(|| computer.path().as_os_str().to_owned());
    let install = install(false, read, None);
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("settings.json");
    std::fs::write(&file, r#"{"island_settings_brought":true}"#).unwrap();
    before_display(file.clone(), &install);
    assert_eq!(Preferences::open(file.clone()).0.get::<Language>(LANGUAGE), Ok(None));
    std::fs::write(&file, "{}").unwrap();
    before_display(file.clone(), &install);
    assert_eq!(Preferences::open(file).0.get::<Language>(LANGUAGE), Ok(Some(Language::English)));
}

#[test]
fn layout_icons_merge_per_page_without_overwriting_new_choices() {
    let mut parts = Map::new();
    parts.insert(
        ISLAND.to_owned(),
        serde_json::json!({
            "layout": {
                "icons": { "@fuyu/todos#main": "star" }
            }
        }),
    );
    let old = serde_json::json!({
        "layout": {
            "icons": {
                "@fuyu/todos#main": "check",
                "@fuyu/music#main": "music"
            }
        }
    });
    fill::<IslandSettings>(&mut parts, ISLAND, old.as_object().unwrap()).unwrap();
    assert_eq!(
        parts[ISLAND]["layout"]["icons"],
        serde_json::json!({
            "@fuyu/todos#main": "star",
            "@fuyu/music#main": "music"
        })
    );
}

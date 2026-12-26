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
        ..IslandSettings::default()
    };
    kept.set(ISLAND, &mine).unwrap();

    bring_from(&kept, &old_install);

    let island: IslandSettings = kept.get(ISLAND).unwrap().unwrap();
    assert_eq!(
        island.clone().cleaned(),
        island,
        "nothing lands outside what the island allows"
    );
    let got = serde_json::to_value(&island).unwrap();
    let usual = serde_json::to_value(IslandSettings::default()).unwrap();
    let untouched = ["bar_items", "gestures", "digits", "next", "previous"];
    let left: Vec<_> = got
        .as_object()
        .unwrap()
        .iter()
        .filter(|(key, value)| usual[*key] == **value)
        .map(|(key, _)| key.as_str())
        .filter(|key| !untouched.contains(key))
        .collect();
    assert_eq!(left, Vec::<&str>::new());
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
    bring_from(&kept, &old_install);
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

    bring_from(&kept, &install(false, read, None));

    assert_eq!(
        kept.get::<MacSettings>(MAC).unwrap(),
        Some(MacSettings { hover_haptic: true, hover_haptic_strength: Strength::Strong, space_sweep: false, space_number: false })
    );
}

#[test]
fn the_language_chosen_here_stays_and_none_is_written_for_one_never_chosen() {
    let folder = tempfile::tempdir().unwrap();
    let (kept, _) = Preferences::open(folder.path().join("settings.json"));
    keep_language(&kept, None).unwrap();
    assert_eq!(kept.get::<Language>(LANGUAGE), Ok(None));
    keep_language(&kept, Some("chinese")).unwrap();
    assert_eq!(
        kept.get::<Language>(LANGUAGE),
        Ok(Some(Language::Chinese))
    );
    keep_language(&kept, Some("english")).unwrap();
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
fn the_old_desktop_comes_over_with_the_widgets_that_have_a_successor() {
    let text = r#"{"enabled":true,"monitorKey":"0,0:2560x1440","widgets":[
        {"id":"world-clock","size":"s","x":2000,"y":32},
        {"id":"water#2","widgetId":"water","size":"s","x":32,"y":32},
        {"id":"battery","size":"s","x":300,"y":32}]}"#;
    let saved = desktop(text);
    assert!(saved.settings.on);
    let widgets: Vec<_> = saved.cards.items.iter().map(|card| card.widget.as_str()).collect();
    assert_eq!(widgets, ["world-clock", "water"]);
    assert_eq!(saved.cards.items[0].home.key, "0,0:2560x1440");
    assert_eq!(desktop("not json"), Saved::default());
}

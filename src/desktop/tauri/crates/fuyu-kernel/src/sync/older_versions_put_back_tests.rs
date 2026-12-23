use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{json, Map, Value};

use super::{devices, falls_back, presets, pushed, screenshots, set_presets, set_screenshots, EIGHT, NEW, OLD};
use crate::{
    settings::TRANSLATION_SETTINGS_KEY,
    settings_file::{
        newer_values::{confirm, put_back_as, PutBack},
        FILE_NAME,
    },
    sync::{
        categories::settings::Local,
        config::{self, SyncBackendKind, SyncConfig},
        round::RoundResult,
        settings_meta::{self, PRESETS_KEY},
        test_devices::Device,
    },
};

const LATER: &str = "2099-01-01T00:00:00.000Z";

fn write(home: &Path, local: &Local, at: &str) {
    let path = home.join(FILE_NAME);
    let mut file: Map<String, Value> = fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    file.extend([("app".to_owned(), json!("fuyu")), ("version".to_owned(), json!(1)), ("exportedAt".to_owned(), json!(at)), ("keys".to_owned(), json!(local.keys))]);
    fs::write(path, json!(file).to_string()).expect("settings");
    settings_meta::save(&home.join(settings_meta::FILE_NAME), &local.meta).expect("times");
}

fn start(home: &Home, local: &mut Local) -> PutBack {
    let done = put_back_as(&home.data, &home.app_data, "devb", NEW).expect("put back");
    assert_eq!(confirm(&home.data).as_ref(), Ok(&done));
    let file: Value = serde_json::from_str(&fs::read_to_string(home.data.join(FILE_NAME)).expect("settings")).expect("json");
    local.keys = file["keys"].as_object().expect("keys").clone();
    local.meta = settings_meta::load(&home.data.join(settings_meta::FILE_NAME)).expect("times");
    done
}

struct Home {
    data: PathBuf,
    app_data: PathBuf,
}

fn synced_home(folder: &Path) -> Home {
    let home = Home { data: folder.with_file_name("home"), app_data: folder.with_file_name("app-data") };
    fs::create_dir_all(&home.data).expect("home");
    let config = SyncConfig { backend: Some(SyncBackendKind::Folder), folder: Some(folder.to_string_lossy().into_owned()), ..SyncConfig::default() };
    config::save(&home.app_data, &config).expect("sync settings");
    home
}

fn goes_back(home: &Home, local: &mut Local) {
    write(&home.data, local, "2026-12-22T00:00:00.000Z");
    assert_eq!(start(home, local), PutBack::default(), "only the copy is made");
}

fn upgrades(home: &Home, local: &mut Local) -> PutBack {
    write(&home.data, local, LATER);
    start(home, local)
}

#[test]
fn seven_days_chosen_on_another_computer_are_not_undone_by_the_upgrade() {
    for chosen_elsewhere in [true, false] {
        let (folder, mut a, mut b, _) = devices(&format!("put-back-history-{chosen_elsewhere}"));
        let home = synced_home(&folder);
        set_screenshots(&mut a, 0, 3);
        sync!(folder, a, b);
        goes_back(&home, &mut b.settings.local);
        b.version = OLD;
        if chosen_elsewhere {
            set_screenshots(&mut a, 7, 3);
            sync!(folder, a, b);
        } else {
            falls_back(&mut b);
            sync!(folder, b, a);
        }
        assert_eq!(screenshots(&b), (7, 3));
        b.version = NEW;
        assert_eq!(upgrades(&home, &mut b.settings.local).no_screenshot_history, !chosen_elsewhere);
        sync!(folder, b, a, b, a);
        let days = if chosen_elsewhere { 7 } else { 0 };
        assert_eq!((screenshots(&a), screenshots(&b)), ((days, 3), (days, 3)));
        let all = |folder: &Path| ["deva", "devb"].map(|device| pushed(folder, device, "settings.json"));
        let settled = all(&folder);
        sync!(folder, b, a, b, a);
        assert_eq!(all(&folder), settled);
    }
}

fn set_engine(device: &mut Device, provider: &str) {
    device.clock.wall += 60_000;
    let mut keys = device.settings.local.keys.clone();
    keys.insert(TRANSLATION_SETTINGS_KEY.into(), Value::String(json!({ "provider": provider, "models": {}, "disabledProviders": [] }).to_string()));
    let (kept, meta) = (device.presets.local.keys.clone(), device.presets.local.meta.clone());
    device.set_settings(keys);
    device.presets.local.keys = kept;
    device.presets.local.meta = meta;
}

fn engine(device: &Device) -> String {
    let text = device.settings.local.keys[TRANSLATION_SETTINGS_KEY].as_str().expect("settings");
    serde_json::from_str::<Value>(text).expect("json")["provider"].as_str().expect("an engine").to_owned()
}

#[test]
fn deepseek_chosen_on_another_computer_is_not_undone_by_the_upgrade() {
    for chosen_elsewhere in [true, false] {
        let (folder, mut a, mut b, _) = devices(&format!("put-back-engine-{chosen_elsewhere}"));
        let home = synced_home(&folder);
        let package = home.data.join("plugins-v3/packages/@fuyu/ecdict");
        fs::create_dir_all(&package).expect("a package");
        fs::write(package.join("package.json"), r#"{ "fuyu": { "inject": ["translator.engines"] } }"#).expect("a manifest");
        fs::write(home.data.join("plugins-v3/plugins.yml"), "- id: \"@fuyu/ecdict\"\n  source: market\n").expect("the list");
        for device in [&mut a, &mut b] {
            device.settings.groups = vec!["translationProvider".into()];
        }
        set_engine(&mut a, "ecdict");
        sync!(folder, a, b);
        assert_eq!(engine(&b), "ecdict");
        goes_back(&home, &mut b.settings.local);
        b.version = OLD;
        let changed = if chosen_elsewhere { &mut a } else { &mut b };
        set_engine(changed, "deepseek");
        sync!(folder, a, b, a);
        assert_eq!((engine(&a), engine(&b)), ("deepseek".into(), "deepseek".into()));
        b.version = NEW;
        assert_eq!(upgrades(&home, &mut b.settings.local).translation_engine(), !chosen_elsewhere);
        sync!(folder, b, a, b, a);
        let kept = if chosen_elsewhere { "deepseek" } else { "ecdict" };
        assert_eq!((engine(&a), engine(&b)), (kept.into(), kept.into()));
        let all = |folder: &Path| ["deva", "devb"].map(|device| pushed(folder, device, "settings.json"));
        let settled = all(&folder);
        sync!(folder, b, a, b, a);
        assert_eq!(all(&folder), settled);
    }
}

#[test]
fn a_preset_deleted_on_another_computer_is_not_brought_back_by_the_upgrade() {
    for (count, long_ago) in [(8, false), (7, false), (7, true)] {
        let (folder, mut a, mut b, _) = devices(&format!("put-back-deleted-{count}-{long_ago}"));
        let home = synced_home(&folder);
        set_presets(&mut a, &EIGHT[..count]);
        sync!(folder, a, b);
        goes_back(&home, &mut b.presets.local);
        b.version = OLD;
        set_presets(&mut a, &EIGHT[..count - 1]);
        sync!(folder, a, b);
        assert_eq!(presets(&b), EIGHT[..count - 1]);
        if long_ago {
            b.presets.local.meta.records.get_mut(PRESETS_KEY).expect("times").tombstones.clear();
        }
        b.version = NEW;
        assert_eq!(upgrades(&home, &mut b.presets.local), PutBack::default());
        sync!(folder, b, a, b);
        assert_eq!(presets(&a), EIGHT[..count - 1]);
        assert_eq!(presets(&b), EIGHT[..count - 1]);
    }
}

fn rename(device: &mut Device, id: &str, name: &str) {
    device.clock.wall += 60_000;
    let mut list: Vec<Value> = serde_json::from_str(device.presets.local.keys[PRESETS_KEY].as_str().expect("presets")).expect("json");
    list.iter_mut().filter(|preset| preset["id"] == id).for_each(|preset| preset["name"] = json!(name));
    device.set_presets(Map::from_iter([(PRESETS_KEY.to_owned(), Value::String(json!(list).to_string()))]));
}

fn name_of(device: &Device, id: &str) -> String {
    let list: Vec<Value> = serde_json::from_str(device.presets.local.keys[PRESETS_KEY].as_str().expect("presets")).expect("json");
    list.iter().find(|preset| preset["id"] == id).and_then(|preset| preset["name"].as_str()).expect("a name").to_owned()
}

#[test]
fn a_preset_put_back_keeps_the_name_it_got_on_another_computer() {
    for (case, seen_here, answered) in [("unseen", false, false), ("seen", true, false), ("answered", false, true)] {
        let (folder, mut a, mut b, _) = devices(&format!("put-back-renamed-{case}"));
        let home = synced_home(&folder);
        set_presets(&mut a, &EIGHT);
        sync!(folder, a, b, a);
        goes_back(&home, &mut b.presets.local);
        b.version = OLD;
        rename(&mut a, "p2", "renamed");
        if seen_here {
            sync!(folder, a, b);
            assert_eq!(name_of(&b, "p2"), "renamed");
        }
        b.clock.wall += 600_000;
        set_presets(&mut b, &["p8", "p7", "p6", "p5", "p4"]);
        if answered {
            sync!(folder, b, a);
        }
        b.version = NEW;
        assert_eq!(upgrades(&home, &mut b.presets.local).presets, ["p2", "p1"], "{case}");
        assert_eq!(name_of(&b, "p2"), "p2", "{case}: the copy is older");
        sync!(folder, a, b, a, b);
        assert_eq!((name_of(&a, "p2"), name_of(&b, "p2")), ("renamed".into(), "renamed".into()), "{case}");
        assert_eq!(presets(&a), ["p8", "p7", "p6", "p5", "p4", "p2", "p1"], "{case}");
        assert_eq!(presets(&b), presets(&a), "{case}");

        rename(&mut b, "p2", "again");
        sync!(folder, b, a, b);
        assert_eq!((name_of(&a, "p2"), name_of(&b, "p2")), ("again".into(), "again".into()), "{case}: a later change here stays");
        let settled = pushed(&folder, "deva", "presets.json");
        sync!(folder, b, a, b, a);
        assert_eq!(pushed(&folder, "deva", "presets.json"), settled, "{case}");
    }
}

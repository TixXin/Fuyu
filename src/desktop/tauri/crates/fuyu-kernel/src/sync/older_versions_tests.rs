use serde_json::{json, Map, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

use super::OlderUntil;
use crate::sync::{
    round::RoundResult,
    settings_meta::PRESETS_KEY,
    test_devices::{temp, Device},
    Hlc,
};

const SCREENSHOTS: &str = "fuyu-screenshot-settings";
const OLD: &str = "0.3.19";
const NEW: &str = "0.4.1-beta.1";

fn devices(name: &str) -> (PathBuf, Device, Device, Device) {
    let root = temp(name);
    let folder = root.join("cloud");
    fs::create_dir_all(&folder).expect("cloud folder");
    let device = |id: &str, version: &'static str| Device { version, ..Device::new(id, &root) };
    (folder, device("deva", NEW), device("devb", OLD), device("devc", NEW))
}

macro_rules! sync {
    ($folder:expr, $($device:ident),+) => {
        $(assert!(matches!($device.sync(&$folder), RoundResult::Done { .. }));)+
    };
}

fn set_screenshots(device: &mut Device, days: u64, delay: u64) {
    device.clock.wall += 60_000;
    let (keys, meta) = (device.presets.local.keys.clone(), device.presets.local.meta.clone());
    device.set_settings(Map::from_iter([(SCREENSHOTS.to_owned(), Value::String(json!({ "historyDays": days, "delaySeconds": delay }).to_string()))]));
    device.presets.local.keys = keys;
    device.presets.local.meta = meta;
}

fn screenshots(device: &Device) -> (u64, u64) {
    let text = device.settings.local.keys[SCREENSHOTS].as_str().expect("settings");
    let value: Value = serde_json::from_str(text).expect("json");
    (value["historyDays"].as_u64().expect("days"), value["delaySeconds"].as_u64().expect("delay"))
}

fn falls_back(old: &mut Device) {
    let (days, delay) = screenshots(old);
    if days == 0 {
        set_screenshots(old, 7, delay);
    }
}

fn pushed(folder: &Path, device: &str, file: &str) -> Vec<u8> {
    fs::read(folder.join(format!("fuyu-sync/devices/{device}/{file}"))).expect("pushed file")
}

#[test]
fn no_screenshot_history_is_not_undone_by_a_version_that_does_not_know_it() {
    let (folder, mut a, mut b, mut c) = devices("older-history");
    set_screenshots(&mut a, 7, 3);
    sync!(folder, a, b, a);
    set_screenshots(&mut a, 0, 3);
    sync!(folder, a, b);
    falls_back(&mut b);
    sync!(folder, b, a);
    let both = |folder: &Path| ["deva", "devb"].map(|device| pushed(folder, device, "settings.json"));
    let settled = both(&folder);
    for _ in 0..3 {
        sync!(folder, b);
        falls_back(&mut b);
        sync!(folder, b, a);
        assert_eq!(screenshots(&a), (0, 3));
        assert_eq!(both(&folder), settled, "the two versions must not answer each other forever");
    }
    sync!(folder, c);
    assert_eq!(screenshots(&c), (0, 3), "a computer that joins now");

    set_screenshots(&mut b, 7, 10);
    sync!(folder, b, a);
    assert_eq!(screenshots(&a), (0, 10), "everything else still comes over");
    set_screenshots(&mut b, 30, 10);
    sync!(folder, b, a);
    assert_eq!(screenshots(&a), (30, 10), "a choice the older version offers is one the user made");
    set_screenshots(&mut b, 7, 10);
    sync!(folder, b, a);
    assert_eq!(screenshots(&a), (7, 10));

    b.clock.wall += 600_000;
    for days in [0, 7, 0, 30] {
        set_screenshots(&mut a, days, 10);
        sync!(folder, a, b);
        assert_eq!(screenshots(&b), (days, 10), "what is chosen on the newer version goes out, also when the clock of the older one is ahead");
        falls_back(&mut b);
        sync!(folder, b, a);
        assert_eq!(screenshots(&a), (days, 10));
    }
}

#[test]
fn only_versions_before_the_first_with_the_new_limits_count_as_older() {
    for version in ["0.3.19", "0.4.0-beta.1", "0.4.0-beta.3", "0.4.0", "0.4.1-alpha.1", "", "unknown"] {
        assert!(super::has_old_limits(version), "{version}");
    }
    for version in [NEW, "0.4.1-beta.2", "0.4.1", "0.5.0-beta.1", "1.0.0"] {
        assert!(!super::has_old_limits(version), "{version}");
    }
}

#[test]
fn no_screenshot_history_comes_back_to_a_computer_once_it_is_upgraded() {
    let (folder, mut a, mut b, _) = devices("older-history-upgrade");
    set_screenshots(&mut a, 0, 3);
    sync!(folder, a, b);
    falls_back(&mut b);
    sync!(folder, b);
    b.version = NEW;
    sync!(folder, b, b, a, b);
    assert_eq!((screenshots(&a), screenshots(&b)), ((0, 3), (0, 3)));
    set_screenshots(&mut b, 7, 3);
    sync!(folder, b, a);
    assert_eq!(screenshots(&a), (7, 3), "the upgraded computer can really choose 7 days");
}

#[test]
fn seven_days_taken_over_from_an_older_version_are_undone_while_that_one_stays_old() {
    for joins in [NEW, OLD] {
        let (folder, mut a, mut b, mut c) = devices(&format!("older-history-three-{joins}"));
        c.version = joins;
        set_screenshots(&mut a, 0, 3);
        sync!(folder, a, b);
        falls_back(&mut b);
        sync!(folder, b);
        let (here, away) = (folder.join("fuyu-sync/devices/deva"), folder.join("not-here-yet"));
        fs::rename(&here, &away).expect("not downloaded yet");
        sync!(folder, c);
        assert_eq!(screenshots(&c), (7, 3));
        fs::rename(&away, &here).expect("downloaded");
        c.version = NEW;
        for _ in 0..3 {
            sync!(folder, c, a, b);
            falls_back(&mut b);
            sync!(folder, b, c);
            assert_eq!(screenshots(&a), (0, 3), "{joins}");
        }
        assert_eq!(screenshots(&c), (0, 3), "{joins}");
        let all = |folder: &Path| ["deva", "devb", "devc"].map(|device| pushed(folder, device, "settings.json"));
        let settled = all(&folder);
        for _ in 0..3 {
            sync!(folder, b, c, a);
            falls_back(&mut b);
            sync!(folder, b, a, c);
            assert_eq!(all(&folder), settled, "{joins}: nobody writes again and again");
        }
    }
}

#[test]
fn a_choice_right_after_the_upgrade_counts_although_the_clock_is_behind() {
    let (folder, mut a, mut b, _) = devices("older-history-clock");
    a.clock.wall += 1_800_000;
    set_screenshots(&mut a, 0, 3);
    sync!(folder, a, b);
    falls_back(&mut b);
    sync!(folder, b);
    b.version = NEW;
    sync!(folder, b, a, b);
    assert_eq!((screenshots(&a), screenshots(&b)), ((0, 3), (0, 3)));
    set_screenshots(&mut b, 7, 3);
    sync!(folder, b, a, b);
    assert_eq!((screenshots(&a), screenshots(&b)), ((7, 3), (7, 3)));
}

#[test]
fn the_time_of_the_upgrade_is_known_again_after_the_device_file_was_damaged() {
    let (folder, mut a, mut b, _) = devices("older-until-lost");
    set_screenshots(&mut a, 0, 3);
    sync!(folder, a, b);
    falls_back(&mut b);
    sync!(folder, b);
    b.version = NEW;
    sync!(folder, b);
    fs::write(folder.join("fuyu-sync/devices/devb/device.json"), b"{\"cut").expect("damage");
    sync!(folder, b, a, b);
    assert_eq!((screenshots(&a), screenshots(&b)), ((0, 3), (0, 3)));
}

#[test]
fn putting_no_history_back_at_the_start_and_through_sync_agree() {
    for answered_first in [false, true] {
        let (folder, mut a, mut b, _) = devices(&format!("older-history-both-{answered_first}"));
        set_screenshots(&mut a, 0, 3);
        sync!(folder, a, b);
        falls_back(&mut b);
        sync!(folder, b);
        b.version = NEW;
        if answered_first {
            sync!(folder, b, a);
        }
        let local = &mut b.settings.local;
        let stamp = local.meta.fields.get_mut(SCREENSHOTS).and_then(|fields| fields.get_mut("historyDays")).expect("a time");
        *stamp = stamp.just_after(&stamp.device);
        local.keys.insert(SCREENSHOTS.into(), Value::String(json!({ "historyDays": 0, "delaySeconds": 3 }).to_string()));
        sync!(folder, b, a, b, a);
        assert_eq!((screenshots(&a), screenshots(&b)), ((0, 3), (0, 3)));
        let all = |folder: &Path| ["deva", "devb"].map(|device| pushed(folder, device, "settings.json"));
        let settled = all(&folder);
        sync!(folder, b, a, b, a);
        assert_eq!(all(&folder), settled);
    }
}

#[test]
fn the_time_of_the_upgrade_is_also_read_when_only_milliseconds_were_written() {
    let until: OlderUntil = serde_json::from_value(json!(5)).expect("milliseconds");
    let at = |ms, counter| Hlc { ms, counter, device: "devb".into() };
    assert!(until.covers(&at(5, 9)) && !until.covers(&at(6, 0)));
    let until: OlderUntil = serde_json::from_value(json!(at(5, 2))).expect("a stamp");
    assert!(until.covers(&at(5, 2)) && !until.covers(&at(5, 3)));
}

fn set_presets(device: &mut Device, names: &[&str]) {
    device.clock.wall += 60_000;
    let list: Vec<Value> = names.iter().map(|name| json!({ "id": name, "name": name, "settings": { "themeMode": "dark" } })).collect();
    device.set_presets(Map::from_iter([(PRESETS_KEY.to_owned(), Value::String(json!(list).to_string()))]));
}

fn presets(device: &Device) -> Vec<String> {
    let text = device.presets.local.keys[PRESETS_KEY].as_str().expect("presets");
    let list: Vec<Value> = serde_json::from_str(text).expect("json");
    list.iter().map(|preset| preset["id"].as_str().expect("id").to_owned()).collect()
}

const EIGHT: [&str; 8] = ["p8", "p7", "p6", "p5", "p4", "p3", "p2", "p1"];

#[test]
fn presets_beyond_the_sixth_are_not_deleted_by_a_version_that_keeps_six() {
    for (name, left, expected) in [
        ("opened", vec!["p8", "p7", "p6", "p5", "p4", "p3"], EIGHT.to_vec()),
        ("deleted-one", vec!["p8", "p7", "p5", "p4", "p3"], vec!["p8", "p7", "p5", "p4", "p3", "p2", "p1"]),
        ("added-one", vec!["new", "p8", "p7", "p6", "p5", "p4"], vec!["new", "p8", "p7", "p6", "p5", "p4", "p3", "p2", "p1"]),
    ] {
        for upgraded in [false, true] {
            let (folder, mut a, mut b, _) = devices(&format!("older-presets-{name}-{upgraded}"));
            set_presets(&mut a, &EIGHT);
            sync!(folder, a, b, a);
            assert_eq!(presets(&b), EIGHT, "{name}");
            set_presets(&mut b, &left);
            sync!(folder, b);
            if upgraded {
                b.version = NEW;
                sync!(folder, b);
            }
            sync!(folder, a, b);
            assert_eq!(presets(&a), expected, "{name}");
            assert_eq!(presets(&b), expected, "{name}");
            let settled = pushed(&folder, "deva", "presets.json");
            sync!(folder, a, b, a);
            assert_eq!(pushed(&folder, "deva", "presets.json"), settled, "{name}");
        }
    }
}

#[test]
fn presets_deleted_by_a_version_without_the_limit_stay_deleted() {
    let (folder, mut a, mut b, _) = devices("new-presets");
    b.version = NEW;
    set_presets(&mut a, &EIGHT);
    sync!(folder, a, b, a);
    set_presets(&mut b, &EIGHT[..6]);
    sync!(folder, b, a);
    assert_eq!(presets(&a), EIGHT[..6]);
}

#[test]
fn deletions_wait_while_it_is_not_known_which_version_made_them() {
    let (folder, mut a, mut b, mut c) = devices("unknown-presets");
    b.version = NEW;
    set_presets(&mut a, &EIGHT);
    sync!(folder, a, b, a, c);
    set_presets(&mut b, &EIGHT[..6]);
    set_screenshots(&mut b, 30, 10);
    sync!(folder, b);
    let info = folder.join("fuyu-sync/devices/devb/device.json");
    let known = fs::read(&info).expect("device info");
    fs::write(&info, b"{\"cut").expect("damage");
    for delay in [3, 5, 10] {
        sync!(folder, a);
        assert_eq!(presets(&a), EIGHT);
        assert_eq!(screenshots(&a).0, 30, "everything else still comes over");
        set_screenshots(&mut a, 30, delay);
        sync!(folder, a, c);
        assert_eq!(screenshots(&c), (30, delay), "and goes out");
    }
    fs::write(&info, known).expect("readable again");
    sync!(folder, a, b);
    assert_eq!(presets(&a), EIGHT[..6]);
    assert_eq!(presets(&b), EIGHT[..6]);
}

#[test]
fn a_computer_that_does_not_tell_its_version_counts_as_older() {
    let (folder, mut a, mut b, _) = devices("no-version");
    set_presets(&mut a, &EIGHT);
    sync!(folder, a, b, a);
    set_presets(&mut b, &EIGHT[..6]);
    sync!(folder, b);
    let info = folder.join("fuyu-sync/devices/devb/device.json");
    let mut known: Value = serde_json::from_slice(&fs::read(&info).expect("device info")).expect("json");
    known.as_object_mut().expect("object").remove("appVersion");
    fs::write(&info, known.to_string()).expect("without a version");
    sync!(folder, a);
    assert_eq!(presets(&a), EIGHT);
}

#[path = "older_versions_put_back_tests.rs"]
mod put_back;

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};

use fuyu_kernel::{
    commands::CommandTable,
    custom_fonts, device_use,
    events::{RecordedEvents, Target},
    ocr_language::{self, Recognizer, Recognizers},
    pets::{self, PetSource},
    platform_support, profile,
};
use serde_json::{json, Value};

fn temp_dir(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("fuyu-kernel-utils-{name}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample_png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}

#[test]
fn platform_ocr_and_device_use_commands_run_through_command_table() {
    let mut table = CommandTable::new();
    platform_support::register(&mut table, || true).unwrap();
    ocr_language::register(&mut table, || {
        Some(Recognizers {
            engine: Some("zh-Hans-CN".into()),
            installed: vec![
                Recognizer { tag: "zh-Hans-CN".into(), name: "Chinese".into() },
                Recognizer { tag: "en-US".into(), name: "English".into() },
            ],
        })
    })
    .unwrap();
    device_use::register(&mut table, || device_use::DeviceUse {
        camera: vec!["Zoom".into()],
        microphone: vec!["Discord".into()],
    })
    .unwrap();

    let support = table.call("get_platform_support", Value::Null).unwrap();
    assert_eq!(support["storePackage"], true);
    assert!(support["os"].is_string());

    let ocr = table.call("ocr_language_status", Value::Null).unwrap();
    assert_eq!(ocr["latin"], "en-US");
    assert_eq!(ocr["latinMissing"], false);

    let devices = table.call("get_device_use", Value::Null).unwrap();
    assert_eq!(devices, json!({ "camera": ["Zoom"], "microphone": ["Discord"] }));
}

#[test]
fn unreadable_recognizers_are_not_reported_as_none_installed() {
    let status = |read: fn() -> Option<Recognizers>| {
        let mut table = CommandTable::new();
        ocr_language::register(&mut table, read).unwrap();
        table.call("ocr_language_status", Value::Null).unwrap()
    };
    assert_eq!(status(|| None), Value::Null);
    assert_eq!(status(|| Some(Recognizers::default()))["installed"], json!([]));
}

#[test]
fn pets_custom_fonts_and_profile_commands_roundtrip_without_tauri() {
    let root = temp_dir("roundtrip");
    let pets_dir = root.join("pets");
    let pet_dir = pets_dir.join("mochi");
    fs::create_dir_all(&pet_dir).unwrap();
    fs::write(pet_dir.join("pet.json"), r#"{"displayName":"Mochi"}"#).unwrap();
    fs::write(pet_dir.join("spritesheet.png"), sample_png(1536, 1872)).unwrap();

    let fonts_dir = root.join("fonts");
    let home_dir = root.join("home");
    fs::create_dir_all(&home_dir).unwrap();
    fs::write(
        home_dir.join("settings.json"),
        json!({
            "app": "fuyu",
            "version": 1,
            "exportedAt": "2026-12-13T00:00:00Z",
            "keys": {
                "fuyu-locale": "zh-CN",
                "fuyu-settings": r#"{"themeMode":"dark","islandMonitor":"DISPLAY1"}"#
            }
        })
        .to_string(),
    )
    .unwrap();

    let events = RecordedEvents::default();
    let mut table = CommandTable::new();
    let roots = vec![(PetSource::App, pets_dir)];
    pets::register(&mut table, move || (roots.clone(), None)).unwrap();
    custom_fonts::register(&mut table, fonts_dir, Arc::new(events.clone())).unwrap();
    profile::register(&mut table, home_dir, "0.3.18".into()).unwrap();

    let listed_pets = table.call("list_pets", Value::Null).unwrap();
    assert_eq!(listed_pets.as_array().unwrap().len(), 1);
    assert_eq!(listed_pets[0]["id"], "mochi");
    let sheet = table.call("get_pet_spritesheet", json!({ "id": "mochi" })).unwrap();
    assert!(sheet.as_str().unwrap().starts_with("data:image/png;base64,"));

    let mut woff2 = b"wOF2".to_vec();
    woff2.extend_from_slice(&[1u8; 32]);
    let imported = table
        .call(
            "import_custom_font",
            json!({ "font": { "name": "Demo", "fileName": "demo.woff2", "bytes": woff2 } }),
        )
        .unwrap();
    let font_id = imported["id"].as_str().unwrap().to_owned();
    assert_eq!(table.call("list_custom_fonts", Value::Null).unwrap().as_array().unwrap().len(), 1);
    table.call("remove_custom_font", json!({ "id": font_id })).unwrap();
    assert!(table.call("list_custom_fonts", Value::Null).unwrap().as_array().unwrap().is_empty());

    let emitted = events.take();
    assert_eq!(emitted.len(), 2);
    assert!(emitted.iter().all(|(target, name, _)| *target == Target::Everywhere && name == custom_fonts::CUSTOM_FONTS_CHANGED));

    let exported = table.call("export_profile_json", Value::Null).unwrap();
    assert_eq!(exported["format"], "fuyu-profile");
    assert_eq!(exported["settings"]["fuyu-locale"], "zh-CN");
    assert!(exported["settings"]["fuyu-settings"].get("islandMonitor").is_none());
    let rendered = profile::format::render(&exported).unwrap();
    let reparsed = table.call("parse_profile", json!({ "text": rendered })).unwrap();
    assert_eq!(reparsed, exported);

    let _ = fs::remove_dir_all(&root);
}

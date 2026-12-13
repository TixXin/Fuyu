use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

fn file(event: &str, name: &str, len: usize) -> SoundPackFile {
    SoundPackFile { event: event.into(), name: name.into(), bytes: vec![1; len] }
}

fn temp_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let base = std::env::temp_dir().join(format!(
        "fuyu-sound-packs-{tag}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    base
}

#[test]
fn ids_are_ascii_slugs_with_the_time() {
    assert_eq!(pack_id("Vibe 8-bit 录音", 255), "vibe-8-bit-ff");
    assert_eq!(pack_id("录音", 16), "pack-10");
    assert!(is_valid_id(&pack_id("A B", 1)));
    assert!(!is_valid_id("../x") && !is_valid_id("") && !is_valid_id("A"));
}

#[test]
fn imports_keep_known_events_and_name_files_by_event() {
    let import = SoundPackImport {
        name: "  Pack\n".into(),
        author: "me".into(),
        license: "CC0-1.0".into(),
        files: vec![
            file("complete", "02-Task-Complete.WAV", 10),
            file("complete", "other.wav", 10),
            file("lunch", "07-lunch.wav", 10),
            file("question", "ask.mp3", 10),
        ],
    };
    let (pack, files) = plan_import(import, "pack-1".into()).expect("plan");
    assert_eq!(pack.name, "Pack");
    assert_eq!(pack.sounds.get("complete").map(String::as_str), Some("complete.wav"));
    assert_eq!(pack.sounds.get("question").map(String::as_str), Some("question.mp3"));
    assert_eq!(pack.sounds.len(), 2);
    assert_eq!(files.len(), 2);
}

#[test]
fn imports_refuse_unknown_formats_large_files_and_empty_packs() {
    let pack = |files| SoundPackImport { name: "p".into(), author: String::new(), license: String::new(), files };
    assert_eq!(plan_import(pack(vec![file("start", "a.exe", 10)]), "p-1".into()).unwrap_err().code(), "soundPack.format");
    assert_eq!(plan_import(pack(vec![file("start", "a.wav", MAX_FILE_BYTES + 1)]), "p-1".into()).unwrap_err().code(), "soundPack.sizeOrEmpty");
    assert_eq!(plan_import(pack(vec![file("lunch", "a.wav", 10)]), "p-1".into()).unwrap_err().code(), "soundPack.empty");
}

#[test]
fn resolves_and_reads_v3_plugin_sound_packs_without_plugin_gone() {
    let base = temp_dir("v3");
    let local = base.join("sound-packs");
    let plugins = base.join("plugins-v3");
    let pkg = plugins.join("packages").join("@acme").join("mech");
    fs::create_dir_all(pkg.join("sounds").join("keys")).unwrap();
    fs::write(pkg.join("sounds").join("keys").join("click.wav"), b"RIFFfakewav").unwrap();
    fs::write(pkg.join("sounds").join("keys").join("done.ogg"), b"OggSfake").unwrap();
    fs::write(
        pkg.join("package.json"),
        r#"{
          "name": "@acme/mech",
          "license": "MIT",
          "fuyu": {
            "soundPacks": [
              {
                "id": "tactile",
                "name": { "zh-CN": "机械青轴", "en": "Tactile" },
                "dir": "sounds/keys",
                "events": {
                  "complete": "done.ogg",
                  "notify": "click.wav",
                  "error": "../outside.wav",
                  "start": "bad.exe"
                }
              },
              {
                "id": "escaped",
                "name": "Escaped",
                "dir": "../outside",
                "events": { "complete": "a.wav" }
              }
            ]
          }
        }"#,
    )
    .unwrap();

    let disabled = BTreeSet::new();
    let packs = scan_plugin_sound_packs(&plugins, &disabled);
    assert_eq!(packs.len(), 1);
    let (pack, _) = &packs[0];
    assert_eq!(pack.id, "plugin:@acme/mech:tactile");
    assert_eq!(pack.name, "机械青轴");
    assert_eq!(pack.name_en.as_deref(), Some("Tactile"));
    assert!(pack.from_plugin);
    assert_eq!(pack.sounds.get("complete").map(String::as_str), Some("done.ogg"));
    assert_eq!(pack.sounds.get("notify").map(String::as_str), Some("click.wav"));
    assert!(!pack.sounds.contains_key("error"));
    assert!(!pack.sounds.contains_key("start"));

    let (resolved, _) = resolve_pack_in(&local, &plugins, &disabled, "plugin:@acme/mech:tactile").expect("plugin pack should resolve");
    assert_eq!(resolved.id, "plugin:@acme/mech:tactile");
    let bytes = read_pack_file_in(&local, &plugins, &disabled, "plugin:@acme/mech:tactile", "click.wav").expect("sound bytes");
    assert_eq!(bytes, b"RIFFfakewav");

    assert_eq!(
        read_pack_file_in(&local, &plugins, &disabled, "plugin:@acme/mech:tactile", "../package.json").unwrap_err().code(),
        "soundPack.fileMissing"
    );

    let disabled_set = BTreeSet::from(["@acme/mech".to_string()]);
    assert_eq!(
        resolve_pack_in(&local, &plugins, &disabled_set, "plugin:@acme/mech:tactile").unwrap_err().code(),
        "soundPack.pluginGone"
    );

    let _ = fs::remove_dir_all(&base);
}

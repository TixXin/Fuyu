use external_storage::drives::{decode_xml, parse_mac_disk_info, parse_windows_drives_json, windows_eject_script};
use external_storage::model::{
    ExternalDrive, FileKind, PromptAnswer, SortBy, StorageEntry, classify_kind, format_bytes, is_hidden_entry,
    natural_cmp, sort_entries,
};
use external_storage::old::parse_old_config;
use external_storage::paths::{
    ancestors_between, build_breadcrumbs, is_case_only_rename, is_inside_root, normalize_path, parent_dir,
    pick_unique_name, split_stem_ext, validate_new_name,
};
use external_storage::prompts::PromptTracker;
use serde_json::json;

fn sample_drive(id: &str, root: &str, name: &str) -> ExternalDrive {
    ExternalDrive {
        id: id.to_owned(),
        root: root.to_owned(),
        name: name.to_owned(),
        removable: true,
        ..ExternalDrive::default()
    }
}

#[test]
fn windows_drive_parser_filters_usb_removable_and_empty_card_readers() {
    let payload = json!([
        { "letter": "C", "label": "System", "driveType": 3, "busType": "NVMe", "totalBytes": 500, "freeBytes": 200, "serial": "1111" },
        { "letter": "Z", "label": "NAS", "driveType": 4, "busType": "Network", "totalBytes": 500, "freeBytes": 200, "serial": "" },
        { "letter": "H", "label": "", "driveType": 2, "busType": "Removable", "totalBytes": null, "freeBytes": null, "serial": "" },
        { "letter": "J", "label": "Zero", "driveType": 2, "busType": "Removable", "totalBytes": 0, "freeBytes": 0, "serial": "" },
        { "letter": "F", "label": "备份硬盘", "driveType": 3, "busType": "USB", "totalBytes": 2000, "freeBytes": 1200, "serial": "B2" },
        { "letter": "E", "label": "", "driveType": 2, "busType": "Removable", "totalBytes": 1000, "freeBytes": 500, "serial": "A1" },
        { "letter": "E", "label": "Duplicate", "driveType": 2, "busType": "Removable", "totalBytes": 1000, "freeBytes": 500, "serial": "A1" }
    ]);
    let drives = parse_windows_drives_json(&payload.to_string()).unwrap();
    assert_eq!(drives.len(), 2);
    assert_eq!((drives[0].id.as_str(), drives[0].root.as_str(), drives[0].name.as_str()), ("win:E:A1", "E:/", "E:"));
    assert_eq!((drives[1].id.as_str(), drives[1].root.as_str(), drives[1].name.as_str()), ("win:F:B2", "F:/", "备份硬盘"));
}

#[test]
fn windows_drive_parser_handles_single_object_and_distinguishes_invalid_from_empty() {
    assert_eq!(parse_windows_drives_json("[]"), Some(Vec::new()));
    assert_eq!(parse_windows_drives_json(""), None);
    assert_eq!(parse_windows_drives_json("not json"), None);
    let single = json!({ "letter": "g", "label": "Card", "driveType": 2, "busType": "Removable", "totalBytes": 64, "freeBytes": 32, "serial": "" });
    let drives = parse_windows_drives_json(&single.to_string()).unwrap();
    assert_eq!(drives.len(), 1);
    assert_eq!((drives[0].id.as_str(), drives[0].root.as_str(), drives[0].name.as_str()), ("win:G", "G:/", "Card"));
}

#[test]
fn mac_plist_parser_decodes_xml_entities_and_filters_internal_or_root() {
    let external = "<plist><dict>\
        <key>VolumeName</key><string>R&amp;D &#38; &lt;Lab&gt; &#x21;</string>\
        <key>MountPoint</key><string>/Volumes/x</string>\
        <key>VolumeUUID</key><string>UUID-1</string>\
        <key>Internal</key><false/>\
        <key>RemovableMediaOrExternalDevice</key><true/>\
        <key>TotalSize</key><integer>1024</integer>\
        <key>APFSContainerFree</key><integer>512</integer>\
        </dict></plist>";
    let drive = parse_mac_disk_info("/Volumes/x", external).unwrap();
    assert_eq!(drive.id, "mac:UUID-1");
    assert_eq!(drive.name, "R&D & <Lab> !");
    assert_eq!((drive.total_bytes, drive.free_bytes), (Some(1024), Some(512)));

    let internal = "<plist><dict><key>VolumeName</key><string>Macintosh HD</string><key>MountPoint</key><string>/Volumes/HD</string><key>Internal</key><true/><key>BusProtocol</key><string>USB</string></dict></plist>";
    assert!(parse_mac_disk_info("/Volumes/HD", internal).is_none());

    let root = "<plist><dict><key>VolumeName</key><string>Root</string><key>MountPoint</key><string>/</string><key>Internal</key><false/></dict></plist>";
    assert!(parse_mac_disk_info("/", root).is_none());

    let thunderbolt = "<plist><dict><key>MountPoint</key><string>/Volumes/TB</string><key>BusProtocol</key><string>Thunderbolt</string><key>DeviceIdentifier</key><string>disk4s1</string></dict></plist>";
    let tb = parse_mac_disk_info("/Volumes/TB", thunderbolt).unwrap();
    assert_eq!((tb.id.as_str(), tb.name.as_str()), ("mac:disk4s1", "TB"));
    assert_eq!(decode_xml("&quot;A&apos;B&quot;"), "\"A'B\"");
}

#[test]
fn eject_script_rejects_bad_letters() {
    assert!(windows_eject_script("E").is_some());
    assert!(windows_eject_script("E1").is_none());
    assert!(windows_eject_script("").is_none());
}

#[test]
fn paths_respect_case_sensitivity_traversal_and_ancestors() {
    assert!(is_inside_root("e:\\Docs\\a.txt", "E:/", true));
    assert!(!is_inside_root("F:/Docs/a.txt", "E:/", true));
    assert!(is_inside_root("/Volumes/USB/a.txt", "/Volumes/USB", false));
    assert!(!is_inside_root("/Volumes/usb/a.txt", "/Volumes/USB", false));
    assert!(!is_inside_root("/Volumes/USB/../Macintosh HD/a.txt", "/Volumes/USB", false));
    assert!(!is_inside_root("/Volumes/USB2/a.txt", "/Volumes/USB", false));

    assert_eq!(normalize_path("E:\\Docs\\sub\\..\\a.txt", true), "E:/Docs/a.txt");
    assert_eq!(parent_dir("E:/", true), None);
    assert_eq!(parent_dir("E:/Docs", true).as_deref(), Some("E:/"));
    assert_eq!(parent_dir("E:/Docs/sub", true).as_deref(), Some("E:/Docs"));
    assert_eq!(parent_dir("/Volumes/USB", false).as_deref(), Some("/Volumes"));

    assert_eq!(ancestors_between("E:/", "E:/", true), Vec::<String>::new());
    assert_eq!(ancestors_between("E:/link/sub", "E:/", true), vec!["E:/link", "E:/link/sub"]);

    let drive = sample_drive("win:E:1", "E:/", "USB");
    let crumbs = build_breadcrumbs(&drive, "E:/Photos/2026", true);
    assert_eq!(
        crumbs.iter().map(|c| (c.name.as_str(), c.path.as_str())).collect::<Vec<_>>(),
        vec![("USB", "E:/"), ("Photos", "E:/Photos"), ("2026", "E:/Photos/2026")]
    );
}

#[test]
fn filenames_validation_case_insensitive_unique_numbering_and_case_only_rename() {
    assert_eq!(validate_new_name("  report.pdf  ").unwrap(), "report.pdf");
    for bad in ["", "   ", ".", "..", "a/b", "a\\b", "a:b", "a*b", "a?b", "a\"b", "a<b", "a>b", "a|b", "a\nb", "a\0b"] {
        assert!(validate_new_name(bad).is_err(), "{bad:?}");
    }
    assert_eq!(split_stem_ext("photo.jpg", false), ("photo", ".jpg"));
    assert_eq!(split_stem_ext(".gitignore", false), (".gitignore", ""));
    assert_eq!(split_stem_ext("folder.v1", true), ("folder.v1", ""));

    let existing = vec!["a.txt".to_owned(), "a (1).txt".to_owned()];
    assert_eq!(pick_unique_name(&existing, "a.txt", false).unwrap(), "a (2).txt");
    assert_eq!(pick_unique_name(&existing, "A.TXT", false).unwrap(), "A (2).TXT");

    assert!(is_case_only_rename("E:/readme.txt", "E:/README.txt", true));
    assert!(is_case_only_rename("/Volumes/USB/readme.txt", "/Volumes/USB/README.txt", false));
    assert!(!is_case_only_rename("E:/readme.txt", "E:/readme.txt", true));
    assert!(!is_case_only_rename("E:/readme.txt", "E:/other.txt", true));
}

#[test]
fn classification_hidden_sorting_and_size_formatting() {
    assert_eq!(classify_kind("dir", true), FileKind::Folder);
    assert_eq!(classify_kind("a.PNG", false), FileKind::Image);
    assert_eq!(classify_kind("a.mp4", false), FileKind::Video);
    assert_eq!(classify_kind("a.flac", false), FileKind::Audio);
    assert_eq!(classify_kind("a.7z", false), FileKind::Archive);
    assert_eq!(classify_kind("a.pdf", false), FileKind::Doc);
    assert_eq!(classify_kind("a.bin", false), FileKind::File);

    assert!(is_hidden_entry(".DS_Store"));
    assert!(is_hidden_entry("$RECYCLE.BIN"));
    assert!(is_hidden_entry("System Volume Information"));
    assert!(is_hidden_entry("found.000"));
    assert!(!is_hidden_entry("Photos"));

    assert_eq!(natural_cmp("img2.png", "img10.png"), std::cmp::Ordering::Less);
    assert_eq!(natural_cmp("Beta.txt", "alpha.txt"), std::cmp::Ordering::Greater);

    let mut items = vec![
        StorageEntry { name: "b.txt".into(), is_dir: false, size: 100, modified_ms: 10, ..StorageEntry::default() },
        StorageEntry { name: "a10.txt".into(), is_dir: false, size: 500, modified_ms: 30, ..StorageEntry::default() },
        StorageEntry { name: "a2.txt".into(), is_dir: false, size: 200, modified_ms: 20, ..StorageEntry::default() },
        StorageEntry { name: "zdir".into(), is_dir: true, size: 0, modified_ms: 1, ..StorageEntry::default() },
    ];
    sort_entries(&mut items, SortBy::Name);
    assert_eq!(items.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["zdir", "a2.txt", "a10.txt", "b.txt"]);
    sort_entries(&mut items, SortBy::Mtime);
    assert_eq!(items.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["zdir", "a10.txt", "a2.txt", "b.txt"]);
    sort_entries(&mut items, SortBy::Size);
    assert_eq!(items.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["zdir", "a10.txt", "a2.txt", "b.txt"]);

    assert_eq!(format_bytes(0), "0 B");
    assert_eq!(format_bytes(512), "512 B");
    assert_eq!(format_bytes(1536), "1.5 KB");
    assert_eq!(format_bytes(10 * 1024), "10 KB");
    assert_eq!(format_bytes(5 * 1024 * 1024 * 1024), "5.0 GB");
}

#[test]
fn prompt_tracker_queues_snoozes_dismisses_and_resets_on_unplug() {
    let mut tracker = PromptTracker::default();
    let d1 = sample_drive("d1", "E:/", "USB 1");
    let d2 = sample_drive("d2", "F:/", "USB 2");

    let init = tracker.sync(std::slice::from_ref(&d1), true, true, 1_000);
    assert!(init.shown.is_none());

    let plug = tracker.sync(&[d1.clone(), d2.clone()], false, true, 2_000);
    assert_eq!(plug.shown.as_ref().unwrap().drive_id, "d2");

    let no = tracker.respond("d2", PromptAnswer::No, 300_000, 3_000);
    assert!(no.accepted && no.hide_banner && tracker.is_dismissed("d2"));

    let stay = tracker.sync(&[d1.clone(), d2.clone()], false, true, 4_000);
    assert!(stay.shown.is_none());

    let unplug = tracker.sync(std::slice::from_ref(&d1), false, true, 5_000);
    assert_eq!(unplug.removed_ids, ["d2"]);
    assert!(!tracker.is_dismissed("d2"));

    let replug = tracker.sync(&[d1.clone(), d2.clone()], false, true, 6_000);
    assert_eq!(replug.shown.as_ref().unwrap().drive_id, "d2");

    let snooze = tracker.respond("d2", PromptAnswer::Snooze, 60_000, 6_000);
    assert_eq!(snooze.snooze_ms, Some(60_000));
    assert!(tracker.due_snooze("d2", &[d1.clone(), d2.clone()], true, 65_999).is_none());
    let due = tracker.due_snooze("d2", &[d1, d2], true, 66_000).unwrap();
    assert_eq!(due.drive_id, "d2");
}

#[test]
fn old_config_parser_normalizes_valid_fields_and_skips_bad_ones() {
    let raw = r#"{"promptOnInsert":false,"snoozeMinutes":10,"sortBy":"size","showHidden":true,"confirmDelete":false,"showOnBar":true}"#;
    let parsed = parse_old_config(raw).unwrap();
    assert_eq!(parsed["promptOnInsert"], json!(false));
    assert_eq!(parsed["snoozeMinutes"], json!(10));
    assert_eq!(parsed["sortBy"], json!("size"));
    assert_eq!(parsed["showHidden"], json!(true));
    assert_eq!(parsed["confirmDelete"], json!(false));
    assert_eq!(parsed["showOnBar"], json!(true));

    let bad = r#"{"snoozeMinutes":99,"sortBy":"bogus","showHidden":"yes"}"#;
    assert!(parse_old_config(bad).unwrap().is_empty());
    assert!(parse_old_config("not json").is_none());
}

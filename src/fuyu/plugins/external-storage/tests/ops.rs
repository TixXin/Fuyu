mod support;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use external_storage::model::{ClipboardItem, ExternalDrive, OpError, SortBy};
use external_storage::ops::{MoveRequest, delete_entry, list_directory, move_entry, rename_entry};
use support::{MockFs, SlimFakeTimer, run_now};

fn drive(id: &str, root: &str, name: &str) -> ExternalDrive {
    ExternalDrive {
        id: id.to_owned(),
        root: root.to_owned(),
        name: name.to_owned(),
        removable: true,
        ..ExternalDrive::default()
    }
}

#[test]
fn list_directory_hides_system_items_sorts_and_falls_back_on_unreadable_folder() {
    let fs = MockFs::default();
    let timer = Arc::new(SlimFakeTimer::default());
    let usb = drive("win:E:1", "E:/", "USB");
    fs.put_dir("E:/Docs");
    fs.put_file_meta("E:/top.txt", b"hello", 100);
    fs.put_file_meta("E:/.DS_Store", b"x", 200);
    fs.put_file_meta("E:/$RECYCLE.BIN", b"x", 300);

    let hidden_off = run_now(list_directory(&fs, timer.clone(), &usb, "E:/", false, SortBy::Name, true));
    assert_eq!(hidden_off.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Docs", "top.txt"]);
    assert!(!hidden_off.can_go_up);
    assert!(hidden_off.fell_back_from.is_none());

    let hidden_on = run_now(list_directory(&fs, timer.clone(), &usb, "E:/", true, SortBy::Name, true));
    assert_eq!(hidden_on.entries.len(), 4);

    fs.mark_unreadable("E:/Docs");
    let fallback = run_now(list_directory(&fs, timer, &usb, "E:/Docs", false, SortBy::Name, true));
    assert_eq!(fallback.fell_back_from.as_deref(), Some("Docs"));
    assert_eq!(fallback.current_path, "E:/");
    assert_eq!(fallback.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Docs", "top.txt"]);
}

#[test]
fn rename_and_move_check_collisions_case_insensitively_on_both_windows_and_macos() {
    let fs = MockFs::default();
    let mac = drive("mac:U1", "/Volumes/USB", "USB");
    fs.put_file("/Volumes/USB/readme.txt", b"one");
    fs.put_file("/Volumes/USB/other.txt", b"two");
    fs.put_dir("/Volumes/USB/Sub");
    fs.put_file("/Volumes/USB/Sub/note.txt", b"existing");
    fs.put_file("/Volumes/USB/NOTE.TXT", b"incoming");

    let case_only = run_now(rename_entry(&fs, std::slice::from_ref(&mac), "/Volumes/USB/readme.txt", "README.txt", false)).unwrap();
    assert_eq!(case_only, "/Volumes/USB/README.txt");

    let collision = run_now(rename_entry(&fs, std::slice::from_ref(&mac), "/Volumes/USB/README.txt", "OTHER.txt", false));
    assert_eq!(collision, Err(OpError::AlreadyExists));
    assert!(fs.has_entry("/Volumes/USB/README.txt"));

    let moved = run_now(move_entry(
        &fs,
        &MoveRequest {
            clipboard: ClipboardItem {
                drive_id: mac.id.clone(),
                path: "/Volumes/USB/NOTE.TXT".to_owned(),
                name: "NOTE.TXT".to_owned(),
                is_dir: false,
            },
            dest_dir: "/Volumes/USB/Sub".to_owned(),
            drives: vec![mac],
            windows: false,
        },
    ))
    .unwrap();
    assert_eq!(moved, "/Volumes/USB/Sub/NOTE (1).TXT");
    assert_eq!(fs.file_bytes("/Volumes/USB/Sub/note.txt").as_deref(), Some(b"existing".as_slice()));
    assert_eq!(fs.file_bytes("/Volumes/USB/Sub/NOTE (1).TXT").as_deref(), Some(b"incoming".as_slice()));
    assert!(fs.rename_calls().iter().all(|(_, _, replace)| !replace));
}

#[test]
fn truncated_listing_and_stat_present_or_unreachable_block_rename_and_move() {
    let fs = MockFs::default();
    let usb = drive("win:E:1", "E:/", "USB");
    fs.put_file("E:/a.txt", b"a");
    fs.put_dir("E:/Full");
    fs.put_file("E:/Full/x.txt", b"x");
    fs.mark_truncated("E:/Full");

    assert_eq!(
        run_now(rename_entry(&fs, std::slice::from_ref(&usb), "E:/Full/x.txt", "y.txt", true)),
        Err(OpError::DirectoryTooLarge)
    );
    assert_eq!(
        run_now(move_entry(
            &fs,
            &MoveRequest {
                clipboard: ClipboardItem {
                    drive_id: usb.id.clone(),
                    path: "E:/a.txt".to_owned(),
                    name: "a.txt".to_owned(),
                    is_dir: false,
                },
                dest_dir: "E:/Full".to_owned(),
                drives: vec![usb.clone()],
                windows: true,
            },
        )),
        Err(OpError::DirectoryTooLarge)
    );

    fs.put_dir("E:/Out");
    fs.put_file("E:/Out/a.txt", b"hidden-existing");
    fs.hide_from_list("E:/Out/a.txt");
    assert_eq!(
        run_now(move_entry(
            &fs,
            &MoveRequest {
                clipboard: ClipboardItem {
                    drive_id: usb.id.clone(),
                    path: "E:/a.txt".to_owned(),
                    name: "a.txt".to_owned(),
                    is_dir: false,
                },
                dest_dir: "E:/Out".to_owned(),
                drives: vec![usb.clone()],
                windows: true,
            },
        )),
        Err(OpError::AlreadyExists)
    );

    fs.put_file("E:/hidden.txt", b"keep");
    fs.hide_from_list("E:/hidden.txt");
    assert_eq!(
        run_now(rename_entry(&fs, std::slice::from_ref(&usb), "E:/a.txt", "hidden.txt", true)),
        Err(OpError::AlreadyExists)
    );

    fs.mark_unreachable("E:/ghost.txt");
    assert_eq!(
        run_now(rename_entry(&fs, &[usb], "E:/a.txt", "ghost.txt", true)),
        Err(OpError::DriveChanged)
    );
    assert!(fs.rename_calls().is_empty());
}

#[test]
fn sleeping_unreachable_ancestor_blocks_delete_rename_and_move() {
    let fs = MockFs::default();
    let timer = Arc::new(SlimFakeTimer::default());
    let usb = drive("win:E:1", "E:/", "USB");
    fs.put_dir("E:/Asleep");
    fs.put_file("E:/Asleep/doc.txt", b"keep");
    fs.put_file("E:/root.txt", b"root");
    fs.mark_unreachable("E:/Asleep");

    assert_eq!(
        run_now(delete_entry(&fs, timer, std::slice::from_ref(&usb), "E:/Asleep/doc.txt", true, &AtomicBool::new(false))),
        Err(OpError::DriveChanged)
    );
    assert_eq!(
        run_now(rename_entry(&fs, std::slice::from_ref(&usb), "E:/Asleep/doc.txt", "new.txt", true)),
        Err(OpError::DriveChanged)
    );
    assert_eq!(
        run_now(move_entry(
            &fs,
            &MoveRequest {
                clipboard: ClipboardItem {
                    drive_id: usb.id.clone(),
                    path: "E:/root.txt".to_owned(),
                    name: "root.txt".to_owned(),
                    is_dir: false,
                },
                dest_dir: "E:/Asleep".to_owned(),
                drives: vec![usb],
                windows: true,
            },
        )),
        Err(OpError::DriveChanged)
    );
    assert!(fs.rename_calls().is_empty());
    assert!(fs.remove_calls().is_empty());
}

#[test]
fn same_drive_move_handles_noop_into_self_and_rejects_cross_drive() {
    let fs = MockFs::default();
    let d1 = drive("win:E:1", "E:/", "USB1");
    let d2 = drive("win:F:2", "F:/", "USB2");
    fs.put_file("E:/note.txt", b"hello");
    fs.put_dir("E:/Archive");
    fs.put_dir("E:/Src/Sub");
    fs.put_dir("F:/Out");

    let noop = run_now(move_entry(
        &fs,
        &MoveRequest {
            clipboard: ClipboardItem {
                drive_id: d1.id.clone(),
                path: "E:/note.txt".to_owned(),
                name: "note.txt".to_owned(),
                is_dir: false,
            },
            dest_dir: "E:/".to_owned(),
            drives: vec![d1.clone(), d2.clone()],
            windows: true,
        },
    ))
    .unwrap();
    assert_eq!(noop, "E:/note.txt");

    let into_self = run_now(move_entry(
        &fs,
        &MoveRequest {
            clipboard: ClipboardItem {
                drive_id: d1.id.clone(),
                path: "E:/Src".to_owned(),
                name: "Src".to_owned(),
                is_dir: true,
            },
            dest_dir: "E:/Src/Sub".to_owned(),
            drives: vec![d1.clone(), d2.clone()],
            windows: true,
        },
    ));
    assert_eq!(into_self, Err(OpError::IntoSelf));

    let cross = run_now(move_entry(
        &fs,
        &MoveRequest {
            clipboard: ClipboardItem {
                drive_id: d1.id.clone(),
                path: "E:/note.txt".to_owned(),
                name: "note.txt".to_owned(),
                is_dir: false,
            },
            dest_dir: "F:/Out".to_owned(),
            drives: vec![d1.clone(), d2],
            windows: true,
        },
    ));
    assert_eq!(cross, Err(OpError::CrossDriveUnsupported));

    let moved = run_now(move_entry(
        &fs,
        &MoveRequest {
            clipboard: ClipboardItem {
                drive_id: d1.id.clone(),
                path: "E:/note.txt".to_owned(),
                name: "note.txt".to_owned(),
                is_dir: false,
            },
            dest_dir: "E:/Archive".to_owned(),
            drives: vec![d1],
            windows: true,
        },
    ))
    .unwrap();
    assert_eq!(moved, "E:/Archive/note.txt");
    assert!(!fs.has_entry("E:/note.txt"));
}

#[test]
fn mutations_through_links_are_rejected_and_delete_inspects_folder_tree_without_following_links() {
    let fs = MockFs::default();
    let timer = Arc::new(SlimFakeTimer::default());
    let usb = drive("win:E:1", "E:/", "USB");
    fs.put_link("E:/link");
    fs.put_file("E:/link/keep.txt", b"secret");
    fs.put_file("E:/own.txt", b"own");
    fs.put_dir("E:/Docs");

    assert_eq!(
        run_now(delete_entry(&fs, timer.clone(), std::slice::from_ref(&usb), "E:/link/keep.txt", true, &AtomicBool::new(false))),
        Err(OpError::OutsideDrive)
    );
    assert_eq!(
        run_now(rename_entry(&fs, std::slice::from_ref(&usb), "E:/link/keep.txt", "x.txt", true)),
        Err(OpError::OutsideDrive)
    );
    assert_eq!(
        run_now(move_entry(
            &fs,
            &MoveRequest {
                clipboard: ClipboardItem {
                    drive_id: usb.id.clone(),
                    path: "E:/own.txt".to_owned(),
                    name: "own.txt".to_owned(),
                    is_dir: false,
                },
                dest_dir: "E:/link".to_owned(),
                drives: vec![usb.clone()],
                windows: true,
            },
        )),
        Err(OpError::OutsideDrive)
    );

    let view_in_link = run_now(list_directory(&fs, timer.clone(), &usb, "E:/link", false, SortBy::Name, true));
    assert!(!view_in_link.safe_for_drag);

    let renamed = run_now(rename_entry(&fs, std::slice::from_ref(&usb), "E:/link", "shortcut", true)).unwrap();
    assert_eq!(renamed, "E:/shortcut");
    run_now(move_entry(
        &fs,
        &MoveRequest {
            clipboard: ClipboardItem {
                drive_id: usb.id.clone(),
                path: "E:/shortcut".to_owned(),
                name: "shortcut".to_owned(),
                is_dir: false,
            },
            dest_dir: "E:/Docs".to_owned(),
            drives: vec![usb.clone()],
            windows: true,
        },
    ))
    .unwrap();
    assert!(fs.has_entry("E:/Docs/shortcut"));
    run_now(delete_entry(&fs, timer.clone(), std::slice::from_ref(&usb), "E:/Docs/shortcut", true, &AtomicBool::new(false))).unwrap();
    assert!(!fs.has_entry("E:/Docs/shortcut"));

    fs.put_dir("E:/Tree/Broken");
    fs.mark_unreadable("E:/Tree/Broken");
    assert_eq!(
        run_now(delete_entry(&fs, timer.clone(), std::slice::from_ref(&usb), "E:/Tree", true, &AtomicBool::new(false))),
        Err(OpError::UnreadableSubtree)
    );
    assert!(fs.has_entry("E:/Tree"));

    fs.put_dir("E:/HugeTree/Sub");
    fs.mark_truncated("E:/HugeTree/Sub");
    assert_eq!(
        run_now(delete_entry(&fs, timer.clone(), std::slice::from_ref(&usb), "E:/HugeTree", true, &AtomicBool::new(false))),
        Err(OpError::UnreadableSubtree)
    );
    assert!(fs.has_entry("E:/HugeTree"));

    assert_eq!(
        run_now(delete_entry(&fs, timer, &[usb], "E:/", true, &AtomicBool::new(false))),
        Err(OpError::CannotModifyRoot)
    );
}

#[test]
fn five_thousand_entry_directory_paces_cleanly_and_reports_truncation() {
    let fs = MockFs::default();
    let timer = Arc::new(SlimFakeTimer::default());
    let usb = drive("win:E:1", "E:/", "USB");
    for i in 0..5_000 {
        fs.put_file(&format!("E:/item_{i:05}_with_long_name_for_pace_budget.txt"), b"x");
    }
    fs.mark_truncated("E:/");
    let view = run_now(list_directory(&fs, timer.clone(), &usb, "E:/", false, SortBy::Name, true));
    assert_eq!(view.entries.len(), 5_000);
    assert!(view.truncated);
    assert!(!timer.waits().is_empty());
}

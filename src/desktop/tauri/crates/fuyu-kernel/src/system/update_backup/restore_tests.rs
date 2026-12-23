use std::{
    fs, io,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
};

use serde_json::json;

use super::{RestoreFailure, STAGING};
use crate::{
    locale::Locale,
    system::update_backup::{
        rollback::{self, AtStartup, Rollback},
        store::{self, Request, BACKUP_DIR, PENDING},
    },
};

const ID: &str = "pre-update-0.4.0-20261201-100000";
const FILES: [&str; 6] =
    ["settings.json", "settings-sync-meta.json", "todos.json", "clipboard-history.db", "clipboard-history.db-wal", "plugins/demo/main.js"];

fn write_all(home: &Path, version: &str) {
    fs::create_dir_all(home.join("plugins/demo")).unwrap();
    for name in FILES {
        fs::write(home.join(name), format!("{version} {name}")).unwrap();
    }
}

fn home_with_a_backup(name: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("fuyu-restore-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    write_all(&home, "old");
    fs::remove_file(home.join("clipboard-history.db-wal")).unwrap();
    let request =
        Request { from_version: "0.4.0", to_version: "0.4.1", snapshot: "{}", now_millis: 1, stamp: "20261201-100000", keep_id: None };
    store::create(&home, &request).unwrap();
    write_all(&home, "current");
    home
}

fn all_are(home: &Path, version: &str) {
    for name in FILES {
        let expected = (version == "current" || name != "clipboard-history.db-wal").then(|| format!("{version} {name}"));
        assert_eq!(fs::read_to_string(home.join(name)).ok(), expected, "{name}");
    }
}

fn staging(home: &Path) -> PathBuf {
    home.join(BACKUP_DIR).join(STAGING)
}

fn apply_watched(home: &Path, before_step: &mut dyn FnMut(&str)) -> Result<Option<String>, RestoreFailure> {
    store::apply_watched(home, before_step, &fuyu_base::fs_write::write_one_of_many)
}

fn lose_power_at(home: &Path, wanted: usize) -> bool {
    let mut step = 0;
    let cut_off = catch_unwind(AssertUnwindSafe(|| {
        apply_watched(home, &mut |_| {
            step += 1;
            assert!(step != wanted, "the power goes out");
        })
    }));
    cut_off.is_err()
}

#[test]
fn nothing_is_replaced_when_a_file_cannot_be_made_ready() {
    let home = home_with_a_backup("not-ready");
    store::prepare_restore(&home, ID).unwrap();
    let in_the_way = staging(&home).join("ready/todos.json");
    let _ = fs::remove_file(&in_the_way);
    fs::create_dir_all(in_the_way.join("inside")).unwrap();
    assert!(matches!(store::apply_pending(&home), Err(RestoreFailure::Stopped(_))));
    all_are(&home, "current");
    assert!(!staging(&home).exists() && !home.join(BACKUP_DIR).join(PENDING).exists());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_restore_cut_off_at_any_step_is_finished_at_the_next_start() {
    for step in 1.. {
        let home = home_with_a_backup("any-step");
        store::prepare_restore(&home, ID).unwrap();
        let cut_off = lose_power_at(&home, step);
        if cut_off {
            assert_eq!(store::apply_pending(&home).unwrap().as_deref(), Some(ID), "step {step}");
        }
        all_are(&home, "old");
        assert!(!staging(&home).exists());
        let _ = fs::remove_dir_all(&home);
        if !cut_off {
            assert!(step > FILES.len(), "only {step} steps were tried");
            return;
        }
    }
}

fn give_up_after_a_power_cut_at(home: &Path, step: usize) -> bool {
    let cut_off = lose_power_at(home, step);
    if cut_off {
        let root = home.join(BACKUP_DIR);
        let marker = fs::read_to_string(root.join(PENDING)).unwrap();
        fs::write(root.join("restore-progress.json"), json!({ "marker": marker, "attempts": 3, "settled": false }).to_string()).unwrap();
        assert!(matches!(store::apply_pending(home), Err(RestoreFailure::Stopped(_))));
        assert!(!staging(home).exists());
    }
    cut_off
}

#[test]
fn giving_up_never_leaves_a_file_beside_the_companion_of_another_one() {
    for step in 1.. {
        let home = home_with_a_backup("given-up");
        store::prepare_restore(&home, ID).unwrap();
        let cut_off = give_up_after_a_power_cut_at(&home, step);
        let read = |name: &str| fs::read_to_string(home.join(name)).ok();
        let database = read("clipboard-history.db").unwrap();
        assert_eq!(read("clipboard-history.db-wal").is_some(), database.starts_with("current"), "step {step}");
        let settings_are_old = read("settings.json").unwrap().starts_with("old");
        assert!(read("settings-sync-meta.json").map_or(settings_are_old, |times| times.starts_with("old") == settings_are_old), "step {step}");
        let _ = fs::remove_dir_all(&home);
        if !cut_off {
            return;
        }
    }
}

#[test]
fn giving_up_keeps_the_times_of_settings_that_already_match_the_backup() {
    let home = home_with_a_backup("same-settings");
    fs::write(home.join("settings.json"), "old settings.json").unwrap();
    store::prepare_restore(&home, ID).unwrap();
    assert!(give_up_after_a_power_cut_at(&home, 2));
    assert_eq!(fs::read_to_string(home.join("settings-sync-meta.json")).unwrap(), "current settings-sync-meta.json");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_log_set_aside_does_not_come_back_to_a_database_an_older_version_used_since() {
    let home = home_with_a_backup("used-since");
    store::prepare_restore(&home, ID).unwrap();
    let mut moved = false;
    let cut_off = catch_unwind(AssertUnwindSafe(|| {
        apply_watched(&home, &mut |file| {
            assert!(!moved, "the power goes out");
            moved = file.ends_with("clipboard-history.db-wal");
        })
    }));
    assert!(cut_off.is_err() && !home.join("clipboard-history.db-wal").exists());
    fs::remove_file(home.join(BACKUP_DIR).join(PENDING)).unwrap();
    fs::write(home.join("clipboard-history.db"), "written by the older version").unwrap();
    assert_eq!(store::apply_pending(&home).unwrap(), None);
    assert!(!home.join("clipboard-history.db-wal").exists() && !staging(&home).exists());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn files_that_change_before_the_restart_need_no_more_room_then() {
    let home = home_with_a_backup("changed-since");
    fs::write(home.join("clipboard-history.db"), "old clipboard-history.db").unwrap();
    store::prepare_restore(&home, ID).unwrap();
    assert!(staging(&home).join("ready/clipboard-history.db").is_file());
    assert_eq!(fs::metadata(staging(&home).join("reserved")).unwrap().len(), 1024 * 1024);
    fs::write(home.join("clipboard-history.db"), "current clipboard-history.db").unwrap();
    assert_eq!(store::apply_pending(&home).unwrap().as_deref(), Some(ID));
    all_are(&home, "old");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn files_that_are_in_use_are_named_and_the_others_are_restored() {
    let home = home_with_a_backup("in-use");
    store::prepare_restore(&home, ID).unwrap();
    for name in ["todos.json", "clipboard-history.db"] {
        fs::remove_file(home.join(name)).unwrap();
        fs::create_dir_all(home.join(name).join("inside")).unwrap();
    }
    let AtStartup::Failed(failure) = rollback::apply_at_startup(&home, "0.4.1") else { panic!("two files were in the way") };
    let RestoreFailure::Incomplete(files) = &failure else { panic!("{failure}") };
    assert_eq!(files.len(), 2);
    assert_eq!(fs::read_to_string(home.join("settings.json")).unwrap(), "old settings.json");
    assert_eq!(fs::read_to_string(home.join("plugins/demo/main.js")).unwrap(), "old plugins/demo/main.js");
    assert_eq!(fs::read_to_string(home.join("clipboard-history.db-wal")).unwrap(), "current clipboard-history.db-wal");
    for locale in [Locale::Chinese, Locale::English] {
        let detail = rollback::startup_reminder(&AtStartup::Failed(failure.clone()), locale).unwrap().detail.unwrap();
        assert!(files.iter().all(|file| detail.contains(file)), "{detail}");
    }
    let _ = fs::remove_dir_all(&home);
}

#[cfg(windows)]
#[test]
fn a_file_another_program_keeps_open_is_the_only_one_left() {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_READ_AND_WRITE: u32 = 3;
    let home = home_with_a_backup("held");
    store::prepare_restore(&home, ID).unwrap();
    let held = fs::OpenOptions::new().read(true).share_mode(SHARE_READ_AND_WRITE).open(home.join("todos.json")).unwrap();
    assert_eq!(store::apply_pending(&home), Err(RestoreFailure::Incomplete(vec!["todos.json".into()])));
    drop(held);
    assert_eq!(fs::read_to_string(home.join("todos.json")).unwrap(), "current todos.json");
    assert_eq!(fs::read_to_string(home.join("settings.json")).unwrap(), "old settings.json");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_program_that_is_only_reading_a_file_does_not_stop_the_restore() {
    let home = home_with_a_backup("read");
    store::prepare_restore(&home, ID).unwrap();
    let reading = fs::File::open(home.join("todos.json")).unwrap();
    assert_eq!(store::apply_pending(&home).unwrap().as_deref(), Some(ID));
    assert_eq!(io::read_to_string(reading).unwrap(), "current todos.json");
    all_are(&home, "old");
    let _ = fs::remove_dir_all(&home);
}

fn block_new_copies(home: &Path, names: &[&str]) {
    for name in names {
        let copy = staging(home).join("ready").join(name);
        assert!(!copy.exists(), "{name} should have been swapped in already");
        fs::create_dir_all(copy.join("no room")).unwrap();
    }
}

#[test]
fn a_restore_goes_on_without_room_once_the_settings_and_their_times_are_in_place() {
    let home = home_with_a_backup("no-room-left");
    store::prepare_restore(&home, ID).unwrap();
    cut_off_before(&home, "todos.json");
    assert_eq!(fs::read_to_string(home.join("settings-sync-meta.json")).unwrap(), "old settings-sync-meta.json");
    block_new_copies(&home, &["settings.json", "settings-sync-meta.json"]);
    assert_eq!(store::apply_pending(&home).unwrap().as_deref(), Some(ID));
    all_are(&home, "old");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn files_that_are_ready_are_still_swapped_in_when_another_one_cannot_be_written_again() {
    let home = home_with_a_backup("one-missing");
    store::prepare_restore(&home, ID).unwrap();
    cut_off_before(&home, "clipboard-history.db-wal");
    fs::write(home.join("todos.json"), "changed since").unwrap();
    block_new_copies(&home, &["todos.json"]);
    assert_eq!(store::apply_pending(&home), Err(RestoreFailure::Incomplete(vec!["todos.json".into()])));
    assert_eq!(fs::read_to_string(home.join("todos.json")).unwrap(), "changed since");
    assert_eq!(fs::read_to_string(home.join("clipboard-history.db")).unwrap(), "old clipboard-history.db");
    assert_eq!(fs::read_to_string(home.join("plugins/demo/main.js")).unwrap(), "old plugins/demo/main.js");
    let _ = fs::remove_dir_all(&home);
}

fn cut_off_before(home: &Path, name: &str) {
    let cut_off = catch_unwind(AssertUnwindSafe(|| {
        apply_watched(home, &mut |file| assert!(!file.ends_with(name), "the power goes out"))
    }));
    assert!(cut_off.is_err());
}

#[test]
fn a_copy_that_is_only_half_there_never_replaces_a_file() {
    let home = home_with_a_backup("half-copies");
    store::prepare_restore(&home, ID).unwrap();
    cut_off_before(&home, "todos.json");
    fs::write(home.join("settings.json"), "changed since").unwrap();
    block_new_copies(&home, &["settings.json"]);
    for name in ["todos.json", "clipboard-history.db", "plugins/demo/main.js"] {
        fs::write(staging(&home).join("ready").join(name), "old").unwrap();
    }
    let Err(RestoreFailure::Incomplete(left)) = store::apply_pending(&home) else { panic!("half copies were taken for whole ones") };
    for name in ["settings.json", "todos.json", "clipboard-history.db", "plugins/demo/main.js"] {
        assert!(left.iter().any(|file| file == name), "{name} is missing in {left:?}");
    }
    assert_eq!(fs::read_to_string(home.join("settings.json")).unwrap(), "changed since");
    for name in ["todos.json", "clipboard-history.db", "clipboard-history.db-wal", "plugins/demo/main.js"] {
        assert_eq!(fs::read_to_string(home.join(name)).unwrap(), format!("current {name}"));
    }
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_disk_that_fills_up_while_a_copy_is_written_again_leaves_the_file_as_it_was() {
    for name in ["todos.json", "clipboard-history.db", "settings.json", "settings-sync-meta.json"] {
        let home = home_with_a_backup("full-again");
        store::prepare_restore(&home, ID).unwrap();
        cut_off_before(&home, "settings-sync-meta.json");
        fs::create_dir_all(staging(&home).join("ready/plugins/demo")).unwrap();
        let _ = fs::remove_file(staging(&home).join("ready").join(name));
        let full_halfway = |path: &Path, bytes: &[u8]| {
            fs::write(path, &bytes[..bytes.len() / 2])?;
            Err(io::Error::from(io::ErrorKind::StorageFull))
        };
        let result = store::apply_watched(&home, &mut |_| {}, &full_halfway);
        let named = if name == "settings-sync-meta.json" { "settings.json" } else { name };
        assert_eq!(result, Err(RestoreFailure::Incomplete(vec![named.to_owned()])), "{name}");
        assert_eq!(fs::read_to_string(home.join(name)).unwrap(), format!("current {name}"));
        assert_eq!(fs::read_to_string(home.join("plugins/demo/main.js")).unwrap(), "old plugins/demo/main.js", "the others are finished");
        for (main, companion) in [("settings.json", "settings-sync-meta.json"), ("clipboard-history.db", "clipboard-history.db-wal")] {
            let version = |file: &str| fs::read_to_string(home.join(file)).ok().map(|text| text.starts_with("current"));
            assert_eq!(version(companion).unwrap_or(false), version(main).unwrap(), "{main} with {name} missing");
        }
        let _ = fs::remove_dir_all(&home);
    }
}

#[cfg(windows)]
#[test]
fn many_files_that_cannot_be_replaced_do_not_hold_up_the_start() {
    use std::time::{Duration, Instant};
    const BLOCKED: usize = 100;
    let home = home_with_a_backup("many-blocked");
    let names: Vec<String> = (0..BLOCKED).map(|n| format!("plugins/demo/{n}.js")).collect();
    for name in &names {
        fs::write(home.join(name), "old").unwrap();
    }
    let request =
        Request { from_version: "0.4.0", to_version: "0.4.1", snapshot: "{}", now_millis: 2, stamp: "20261202-100000", keep_id: None };
    store::create(&home, &request).unwrap();
    store::prepare_restore(&home, "pre-update-0.4.0-20261202-100000").unwrap();
    for name in &names {
        fs::remove_file(home.join(name)).unwrap();
        fs::create_dir_all(home.join(name).join("inside")).unwrap();
    }
    let started = Instant::now();
    let Err(RestoreFailure::Incomplete(left)) = store::apply_pending(&home) else { panic!("they were in the way") };
    assert_eq!(left.len(), BLOCKED);
    assert!(started.elapsed() < Duration::from_secs(15), "{:?}", started.elapsed());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn files_made_ready_do_not_pile_up() {
    let home = home_with_a_backup("leftovers");
    store::prepare_restore(&home, ID).unwrap();
    assert!(staging(&home).join("ready/todos.json").is_file());
    let later = Request { from_version: "0.4.1", to_version: "0.4.2", snapshot: "{}", now_millis: 2, stamp: "20261222-100000", keep_id: None };
    store::create(&home, &later).unwrap();
    assert!(staging(&home).join("ready/todos.json").is_file(), "a backup made before the restart leaves them alone");
    store::cancel_restore(&home).unwrap();
    assert!(!staging(&home).exists());

    let going_back = Rollback { from_version: "0.4.1".into(), to_version: "0.4.0".into() };
    rollback::prepare(&home, ID, &going_back, "{}").unwrap();
    assert!(!staging(&home).exists(), "the older version restores by itself and needs the room");
    store::cancel_restore(&home).unwrap();

    fs::create_dir_all(staging(&home).join("ready")).unwrap();
    fs::write(staging(&home).join("ready/todos.json"), "left by a power cut").unwrap();
    assert_eq!(store::apply_pending(&home).unwrap(), None);
    assert!(!staging(&home).exists());
    all_are(&home, "current");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_full_disk_is_told_apart_and_says_how_much_room_is_needed() {
    let full = RestoreFailure::from_write("todos.json", &io::Error::from(io::ErrorKind::StorageFull), 5 * 1024 * 1024 + 1);
    assert_eq!(full, RestoreFailure::NoRoom { megabytes: 6 });
    assert!(matches!(RestoreFailure::from_write("todos.json", &io::Error::from(io::ErrorKind::PermissionDenied), 1), RestoreFailure::Stopped(_)));
    for (locale, unchanged) in [(Locale::Chinese, "没有动过"), (Locale::English, "No data file was changed")] {
        let detail = rollback::startup_reminder(&AtStartup::Failed(full.clone()), locale).unwrap().detail.unwrap();
        assert!(detail.contains("6 MB") && detail.contains(unchanged), "{detail}");
    }
}

#[test]
fn a_long_list_of_files_is_cut_short() {
    let files: Vec<String> = (1..=5).map(|n| format!("plugins/{n}.js")).collect();
    let detail = rollback::startup_reminder(&AtStartup::Failed(RestoreFailure::Incomplete(files)), Locale::Chinese).unwrap().detail.unwrap();
    assert!(detail.contains("plugins/3.js 等 5 个") && !detail.contains("plugins/4.js"), "{detail}");
}

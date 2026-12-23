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
    rollback::prepare_restore(&home, ID, "0.4.1", None).unwrap();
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
        rollback::prepare_restore(&home, ID, "0.4.1", None).unwrap();
        let cut_off = lose_power_at(&home, step);
        if cut_off {
            store::apply_pending(&home).unwrap();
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

fn give_up(home: &Path) {
    let root = home.join(BACKUP_DIR);
    let Ok(marker) = fs::read_to_string(root.join(PENDING)) else {
        assert_eq!(store::apply_pending(home).unwrap(), None);
        return;
    };
    fs::write(root.join("restore-progress.json"), json!({ "marker": marker, "attempts": 3, "settled": false }).to_string()).unwrap();
    assert!(matches!(store::apply_pending(home), Err(RestoreFailure::Stopped(_))));
    assert!(!staging(home).exists());
}

fn give_up_after_a_power_cut_at(home: &Path, step: usize) -> bool {
    let cut_off = lose_power_at(home, step);
    if cut_off {
        give_up(home);
    }
    cut_off
}

#[test]
fn giving_up_never_leaves_a_file_beside_the_companion_of_another_one() {
    for step in 1.. {
        let home = home_with_a_backup("given-up");
        rollback::prepare_restore(&home, ID, "0.4.1", None).unwrap();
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
    rollback::prepare_restore(&home, ID, "0.4.1", None).unwrap();
    let mut seen = 0;
    let cut_off = catch_unwind(AssertUnwindSafe(|| {
        apply_watched(&home, &mut |file| {
            seen += usize::from(file.ends_with("settings-sync-meta.json"));
            assert!(seen < 2, "the power goes out");
        })
    }));
    assert!(cut_off.is_err());
    give_up(&home);
    assert_eq!(fs::read_to_string(home.join("settings-sync-meta.json")).unwrap(), "current settings-sync-meta.json");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_log_set_aside_does_not_come_back_to_a_database_an_older_version_used_since() {
    let home = home_with_a_backup("used-since");
    rollback::prepare_restore(&home, ID, "0.4.1", None).unwrap();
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
    rollback::prepare_restore(&home, ID, "0.4.1", None).unwrap();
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
    rollback::prepare_restore(&home, ID, "0.4.1", None).unwrap();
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
    rollback::prepare_restore(&home, ID, "0.4.1", None).unwrap();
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
    rollback::prepare_restore(&home, ID, "0.4.1", None).unwrap();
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
    rollback::prepare_restore(&home, ID, "0.4.1", None).unwrap();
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
    rollback::prepare_restore(&home, ID, "0.4.1", None).unwrap();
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
    rollback::prepare_restore(&home, ID, "0.4.1", None).unwrap();
    cut_off_before(&home, "todos.json");
    fs::write(home.join("settings.json"), "changed since").unwrap();
    block_new_copies(&home, &["settings.json"]);
    for name in ["todos.json", "clipboard-history.db", "plugins/demo/main.js"] {
        fs::write(staging(&home).join("ready").join(name), "old").unwrap();
    }
    let result = store::apply_watched(&home, &mut |_| {}, &full_from(1));
    let Err(RestoreFailure::Incomplete(left)) = result else { panic!("half copies were taken for whole ones") };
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
        rollback::prepare_restore(&home, ID, "0.4.1", None).unwrap();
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
    rollback::prepare_restore(&home, "pre-update-0.4.0-20261202-100000", "0.4.1", None).unwrap();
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
    rollback::prepare_restore(&home, ID, "0.4.1", None).unwrap();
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

const PAGE: &str = r#"{"fuyu-daily-widgets":"current"}"#;

fn ask_to_restore(home: &Path) {
    rollback::prepare_restore(home, ID, "0.4.1", Some(PAGE)).unwrap();
}

fn page_given_back(home: &Path) -> bool {
    let state = rollback::state(home);
    assert!(!state.pending);
    let Some(unfinished) = state.unfinished else { return false };
    assert_eq!((unfinished.to_version.as_str(), unfinished.outdated), (ID, false));
    assert_eq!(unfinished.local_storage.unwrap()["fuyu-daily-widgets"], "current");
    true
}

fn full_from(nth: usize) -> impl Fn(&Path, &[u8]) -> io::Result<()> {
    let written = std::cell::Cell::new(0);
    move |path, bytes| {
        written.set(written.get() + 1);
        if written.get() < nth {
            return fuyu_base::fs_write::write_one_of_many(path, bytes);
        }
        fs::write(path, &bytes[..bytes.len() / 2])?;
        Err(io::Error::from(io::ErrorKind::StorageFull))
    }
}

fn lose_what_was_made_ready(home: &Path) {
    let _ = fs::remove_dir_all(staging(home).join("ready"));
}

#[test]
fn a_disk_that_fills_up_at_any_file_when_asking_changes_nothing() {
    for nth in 1.. {
        let home = home_with_a_backup("full-when-asking");
        let asked = store::Asked { from_version: "0.4.1", to_version: None, page: Some(PAGE) };
        let result = store::prepare(&home, ID, &asked, &full_from(nth));
        all_are(&home, "current");
        let state = rollback::state(&home);
        assert!(state.unfinished.is_none());
        assert_eq!(state.pending, result.is_ok(), "write {nth}");
        let done = result.is_ok();
        if let Err(error) = result {
            assert_eq!(error.code(), "updateBackup.noRoom");
            assert!(!staging(&home).exists() && !home.join(BACKUP_DIR).join(PENDING).exists());
            assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Nothing);
            all_are(&home, "current");
        }
        let _ = fs::remove_dir_all(&home);
        if done {
            assert!(nth >= FILES.len(), "only {nth} writes were tried");
            return;
        }
    }
}

#[test]
fn a_page_or_marker_that_cannot_be_written_when_asking_changes_nothing() {
    for blocked in ["rollback-local-storage.json.tmp", "restore-pending.json.tmp", "rollback-unfinished.json", "rollback-outdated.json", "rollback-put-in-place.json.tmp"] {
        let home = home_with_a_backup("no-marker");
        fs::create_dir_all(home.join(BACKUP_DIR).join(blocked).join("inside")).unwrap();
        assert_eq!(rollback::prepare_restore(&home, ID, "0.4.1", Some(PAGE)).unwrap_err().code(), "updateBackup.notReady", "{blocked}");
        assert!(!staging(&home).exists() && !home.join(BACKUP_DIR).join(PENDING).exists());
        all_are(&home, "current");
        let _ = fs::remove_dir_all(&home);
    }
}

#[test]
fn a_disk_that_fills_up_at_any_file_at_the_start_changes_nothing_and_gives_the_page_back() {
    for nth in 1.. {
        let home = home_with_a_backup("full-at-start");
        ask_to_restore(&home);
        lose_what_was_made_ready(&home);
        let result = store::apply_watched(&home, &mut |_| {}, &full_from(nth));
        if result.is_ok() {
            all_are(&home, "old");
            assert!(!page_given_back(&home));
            assert!(nth >= FILES.len() - 1, "only {nth} writes were tried");
            let _ = fs::remove_dir_all(&home);
            return;
        }
        assert!(matches!(result, Err(RestoreFailure::NoRoom { .. })), "{result:?}");
        all_are(&home, "current");
        assert!(page_given_back(&home), "write {nth}");
        assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Nothing);
        all_are(&home, "current");
        assert!(page_given_back(&home), "no window was opened in between");
        let _ = fs::remove_dir_all(&home);
    }
}

fn page_follows_the_settings(home: &Path, when: &str) {
    let settings_are_current = fs::read_to_string(home.join("settings.json")).unwrap().starts_with("current");
    assert_eq!(page_given_back(home), settings_are_current, "{when}");
}

#[test]
fn the_page_goes_with_the_files_wherever_the_power_goes_out() {
    for step in 1.. {
        let mut cut_off = false;
        for next in ["fine", "cut off again", "full", "given up"] {
            let home = home_with_a_backup("page-any-step");
            ask_to_restore(&home);
            cut_off = lose_power_at(&home, step);
            let when = format!("step {step}, then {next}");
            match next {
                "full" => {
                    lose_what_was_made_ready(&home);
                    let _ = store::apply_watched(&home, &mut |_| {}, &full_from(1));
                }
                "given up" if cut_off => give_up(&home),
                "cut off again" => {
                    lose_power_at(&home, step);
                    store::apply_pending(&home).unwrap();
                }
                _ => {
                    store::apply_pending(&home).unwrap();
                }
            }
            page_follows_the_settings(&home, &when);
            if ["fine", "cut off again"].contains(&next) {
                all_are(&home, "old");
            }
            let _ = fs::remove_dir_all(&home);
        }
        if !cut_off {
            assert!(step > FILES.len(), "only {step} steps were tried");
            return;
        }
    }
}

#[test]
fn a_restore_that_fails_still_gives_the_page_back_when_the_power_goes_out_meanwhile() {
    for step in 1.. {
        let home = home_with_a_backup("fails-and-cut-off");
        ask_to_restore(&home);
        lose_what_was_made_ready(&home);
        let mut at = 0;
        let cut_off = catch_unwind(AssertUnwindSafe(|| {
            let mut watch = |_: &str| {
                at += 1;
                assert!(at != step, "the power goes out");
            };
            store::apply_watched(&home, &mut watch, &full_from(2))
        }))
        .is_err();
        let _ = store::apply_watched(&home, &mut |_| {}, &full_from(1));
        all_are(&home, "current");
        assert!(page_given_back(&home), "step {step}");
        assert!(!staging(&home).exists());
        let _ = fs::remove_dir_all(&home);
        if !cut_off {
            assert!(step > 3, "only {step} steps were tried");
            return;
        }
    }
}

#[test]
fn a_page_is_given_back_when_only_the_settings_could_not_be_replaced() {
    for (blocked, given_back) in [("settings.json", true), ("todos.json", false)] {
        let home = home_with_a_backup("one-blocked");
        ask_to_restore(&home);
        fs::remove_file(home.join(blocked)).unwrap();
        fs::create_dir_all(home.join(blocked).join("inside")).unwrap();
        assert_eq!(store::apply_pending(&home), Err(RestoreFailure::Incomplete(vec![blocked.into()])));
        assert_eq!(page_given_back(&home), given_back, "{blocked}");
        let _ = fs::remove_dir_all(&home);
    }
}

#[test]
fn a_marker_that_cannot_be_renamed_is_not_restored_later() {
    let home = home_with_a_backup("marker-stuck");
    ask_to_restore(&home);
    lose_what_was_made_ready(&home);
    fs::create_dir_all(home.join(BACKUP_DIR).join("rollback-unfinished.json/inside")).unwrap();
    assert!(store::apply_watched(&home, &mut |_| {}, &full_from(1)).is_err());
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Nothing);
    all_are(&home, "current");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_file_let_go_before_the_end_is_replaced_after_all() {
    for blocked in ["todos.json", "clipboard-history.db"] {
        let home = home_with_a_backup("let-go");
        ask_to_restore(&home);
        fs::remove_file(home.join(blocked)).unwrap();
        fs::create_dir_all(home.join(blocked).join("inside")).unwrap();
        let result = apply_watched(&home, &mut |file| {
            if file.ends_with("main.js") {
                fs::remove_dir_all(home.join(blocked)).unwrap();
            }
        });
        assert_eq!(result.unwrap().as_deref(), Some(ID), "{blocked}");
        all_are(&home, "old");
        let _ = fs::remove_dir_all(&home);
    }
}

#[test]
fn the_times_of_the_settings_are_tried_again_before_giving_up_on_them() {
    let home = home_with_a_backup("times-late");
    ask_to_restore(&home);
    let times = home.join("settings-sync-meta.json");
    let mut in_the_way = false;
    let result = apply_watched(&home, &mut |file| {
        if !in_the_way && Path::new(file) == times {
            in_the_way = true;
            fs::create_dir_all(times.join("inside")).unwrap();
        } else if in_the_way && file.ends_with("main.js") {
            fs::remove_dir_all(&times).unwrap();
        }
    });
    assert_eq!(result.unwrap().as_deref(), Some(ID));
    all_are(&home, "old");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_copy_that_cannot_be_written_again_does_not_keep_the_later_ones_from_it() {
    let home = home_with_a_backup("later-copies");
    ask_to_restore(&home);
    cut_off_before(&home, "todos.json");
    let ready = staging(&home).join("ready");
    for name in ["todos.json", "plugins/demo/main.js"] {
        fs::remove_file(ready.join(name)).unwrap();
    }
    fs::create_dir_all(ready.join("todos.json/in-the-way")).unwrap();
    assert_eq!(store::apply_pending(&home), Err(RestoreFailure::Incomplete(vec!["todos.json".into()])));
    assert_eq!(fs::read_to_string(home.join("plugins/demo/main.js")).unwrap(), "old plugins/demo/main.js");
    let _ = fs::remove_dir_all(&home);
}

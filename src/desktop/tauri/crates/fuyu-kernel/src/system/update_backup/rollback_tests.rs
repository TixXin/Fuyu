use std::{
    fs,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
};

use serde::Deserialize;
use serde_json::json;

use super::{
    rollback::{self, AtStartup, Rollback},
    store::{self, Request, BACKUP_DIR, KEEP, PENDING},
    RestoreFailure,
};
use crate::locale::Locale;

const OLD: &str = "pre-update-0.4.0-20261201-100000";
const PROGRESS: &str = "restore-progress.json";

fn temp_home(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-rollback-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn backup(home: &Path, from: &str, to: &str, at: i64, stamp: &str, snapshot: &str) {
    backup_keeping(home, from, to, at, stamp, snapshot, None);
}

fn backup_keeping(home: &Path, from: &str, to: &str, at: i64, stamp: &str, snapshot: &str, keep_id: Option<&str>) {
    store::create(home, &Request { from_version: from, to_version: to, snapshot, now_millis: at, stamp, keep_id }).unwrap();
}

fn protective_backup(home: &Path, day: i64) {
    backup_keeping(home, "0.4.1", "0.4.0", day, &format!("202612{day}-100000"), "{}", Some(OLD));
}

fn ordinary_backup(home: &Path, day: i64) {
    backup(home, "0.4.1", "0.4.2", day, &format!("202612{day}-100000"), "{}");
}

fn home_whose_oldest_of_three_backups_is(name: &str) -> PathBuf {
    let home = home_with_an_old_and_a_kept_backup(name);
    ordinary_backup(&home, 23);
    home
}

fn kept_ids(home: &Path) -> Vec<String> {
    let list = serde_json::to_value(store::list(home)).unwrap();
    list["backups"].as_array().unwrap().iter().map(|backup| backup["id"].as_str().unwrap().to_owned()).collect()
}

fn home_with_an_old_and_a_kept_backup(name: &str) -> PathBuf {
    let home = temp_home(name);
    fs::write(home.join("settings.json"), "old settings").unwrap();
    fs::write(home.join("todos.json"), "old todos").unwrap();
    backup(&home, "0.4.0", "0.4.1", 1, "20261201-100000", r#"{"fuyu-daily-widgets":"old"}"#);
    fs::write(home.join("settings.json"), "current settings").unwrap();
    fs::write(home.join("todos.json"), "current todos").unwrap();
    backup(&home, "0.4.1", "0.4.0", 2, "20261222-100000", r#"{"fuyu-daily-widgets":"current"}"#);
    home
}

fn going_back(to: &str) -> Rollback {
    Rollback { from_version: "0.4.1".into(), to_version: to.into() }
}

const PAGE: &str = r#"{"fuyu-daily-widgets":"written while downloading","other":"x"}"#;

fn prepare(home: &Path, to: &str) {
    rollback::prepare(home, OLD, &going_back(to), PAGE).unwrap();
}

fn todos(home: &Path) -> String {
    fs::read_to_string(home.join("todos.json")).unwrap()
}

fn marker(home: &Path) -> PathBuf {
    home.join(BACKUP_DIR).join(PENDING)
}

fn shown_as_pending(home: &Path) -> serde_json::Value {
    serde_json::to_value(store::list(home)).unwrap()["pendingRestore"].clone()
}

fn note_progress(home: &Path, attempts: u32, settled: bool) {
    let text = fs::read_to_string(marker(home)).unwrap();
    let progress = json!({ "marker": text, "attempts": attempts, "settled": settled });
    fs::write(home.join(BACKUP_DIR).join(PROGRESS), progress.to_string()).unwrap();
}

#[test]
fn a_rollback_whose_installer_never_finished_keeps_the_current_data() {
    let home = home_with_an_old_and_a_kept_backup("unfinished");
    prepare(&home, "0.4.0");
    assert!(rollback::state(&home).pending);

    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::RollbackUnfinished("0.4.0".into()));

    assert_eq!(todos(&home), "current todos");
    assert_eq!(fs::read_to_string(home.join("settings.json")).unwrap(), "current settings");
    assert!(!marker(&home).exists());
    let state = rollback::state(&home);
    assert!(!state.pending);
    let unfinished = state.unfinished.expect("the page can put its own data back");
    assert_eq!(unfinished.to_version, "0.4.0");
    assert_eq!(unfinished.local_storage.unwrap()["fuyu-daily-widgets"], "written while downloading");

    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Nothing);
    assert_eq!(todos(&home), "current todos");

    prepare(&home, "0.4.0");
    let again = rollback::state(&home);
    assert!(again.pending && again.unfinished.is_none(), "a new try forgets the earlier one");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_failed_install_can_be_settled_by_any_window_without_a_restart() {
    let home = home_with_an_old_and_a_kept_backup("failed-install");
    assert_eq!(rollback::give_up(&home), None);
    assert!(rollback::state(&home).unfinished.is_none());
    prepare(&home, "0.4.0");
    assert_eq!(rollback::give_up(&home).as_deref(), Some("0.4.0"));
    assert!(!marker(&home).exists());
    let state = rollback::state(&home);
    assert!(!state.pending);
    assert_eq!(state.unfinished.unwrap().local_storage.unwrap()["fuyu-daily-widgets"], "written while downloading");
    store::cancel_restore(&home).unwrap();
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Nothing);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_full_disk_does_not_lose_what_the_page_held_before_going_back() {
    let home = home_with_an_old_and_a_kept_backup("disk-full");
    prepare(&home, "0.4.0");
    fs::create_dir(home.join(BACKUP_DIR).join("rollback-unfinished.json.tmp")).unwrap();
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::RollbackUnfinished("0.4.0".into()));
    assert!(!marker(&home).exists());
    let state = rollback::state(&home);
    assert!(!state.pending);
    let unfinished = state.unfinished.expect("nothing new can be written, the note is still there");
    assert_eq!(unfinished.to_version, "0.4.0");
    assert_eq!(unfinished.local_storage.unwrap()["fuyu-daily-widgets"], "written while downloading");
    let _ = fs::remove_dir_all(&home);
}

fn home_with_a_noted_rollback(name: &str) -> PathBuf {
    let home = home_with_an_old_and_a_kept_backup(name);
    prepare(&home, "0.4.0");
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::RollbackUnfinished("0.4.0".into()));
    home
}

fn age_the_note(home: &Path, hours: i64) {
    let path = home.join(BACKUP_DIR).join("rollback-unfinished.json");
    let mut note: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    note["preparedAt"] = json!(note["preparedAt"].as_i64().unwrap() - hours * 3_600_000);
    fs::write(&path, note.to_string()).unwrap();
}

#[test]
fn an_outdated_note_leaves_it_to_the_page_whether_anyone_used_it_since() {
    for (name, running, hours) in [("noted-other-version", "0.4.2", 0), ("noted-weeks-ago", "0.4.1", 21 * 24)] {
        let home = home_with_a_noted_rollback(name);
        age_the_note(&home, hours);
        for _ in 0..2 {
            assert_eq!(rollback::apply_at_startup(&home, running), AtStartup::Nothing);
            let state = rollback::state(&home);
            let unfinished = state.unfinished.expect("the page decides");
            assert!(!state.pending && unfinished.outdated, "{name}");
            assert_eq!(unfinished.to_version, "0.4.0");
            assert_eq!(unfinished.local_storage.unwrap()["fuyu-daily-widgets"], "written while downloading");
            assert_eq!(unfinished.put_in_place.unwrap()["fuyu-daily-widgets"], "old");
        }
        let _ = fs::remove_dir_all(&home);
    }
}

#[test]
fn an_outdated_note_can_be_compared_after_newer_backups_pushed_its_own_out() {
    let home = home_with_an_old_and_a_kept_backup("noted-no-backup");
    rollback::prepare_restore(&home, OLD, "0.4.1", Some(PAGE)).unwrap();
    note_progress(&home, 3, false);
    assert!(matches!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Failed(_)));
    for day in 23..26 {
        ordinary_backup(&home, day);
    }
    assert!(!kept_ids(&home).contains(&OLD.to_owned()));
    assert_eq!(rollback::apply_at_startup(&home, "0.4.2"), AtStartup::Nothing);
    let unfinished = rollback::state(&home).unfinished.unwrap();
    assert!(unfinished.outdated);
    assert_eq!(unfinished.put_in_place.unwrap()["fuyu-daily-widgets"], "old");
    fs::remove_file(home.join(BACKUP_DIR).join("rollback-put-in-place.json")).unwrap();
    assert!(rollback::state(&home).unfinished.unwrap().put_in_place.is_none());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_page_that_was_used_since_is_left_alone_and_the_user_is_told_once() {
    for locale in [Locale::Chinese, Locale::English] {
        let home = home_with_a_noted_rollback("noted-used");
        assert_eq!(rollback::apply_at_startup(&home, "0.4.2"), AtStartup::Nothing);
        let told = rollback::page_not_put_back(&home, locale).expect("reminder");
        assert!(told.title.contains("0.4.0"));
        assert!(told.detail.unwrap().contains(if locale == Locale::Chinese { "升级前的备份" } else { "Backups before updates" }));
        assert!(rollback::state(&home).unfinished.is_none());
        assert!(rollback::page_not_put_back(&home, locale).is_none());
        let _ = fs::remove_dir_all(&home);
    }
}

#[test]
fn a_failed_restore_nobody_opened_a_window_after_is_outdated_the_same_way() {
    let home = home_with_an_old_and_a_kept_backup("restore-outdated");
    rollback::prepare_restore(&home, OLD, "0.4.1", Some(PAGE)).unwrap();
    note_progress(&home, 3, false);
    assert!(matches!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Failed(_)));
    assert!(!rollback::state(&home).unfinished.unwrap().outdated);
    assert_eq!(rollback::apply_at_startup(&home, "0.4.2"), AtStartup::Nothing);
    let unfinished = rollback::state(&home).unfinished.unwrap();
    assert_eq!((unfinished.to_version.as_str(), unfinished.outdated), (OLD, true));
    assert!(!rollback::page_not_put_back(&home, Locale::Chinese).unwrap().title.contains(OLD));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_kept_page_that_cannot_be_read_is_told_instead_of_passed_over() {
    let home = home_with_a_noted_rollback("page-unreadable");
    let page = home.join(BACKUP_DIR).join("rollback-local-storage.json");
    fs::remove_file(&page).unwrap();
    fs::create_dir(&page).unwrap();
    assert!(rollback::state(&home).unfinished.unwrap().local_storage.is_none());
    assert!(rollback::page_not_put_back(&home, Locale::Chinese).unwrap().title.contains("0.4.0"));
    assert!(rollback::state(&home).unfinished.is_none());
    let _ = fs::remove_dir_all(&home);
}

#[cfg(windows)]
#[test]
fn a_marker_another_program_holds_is_given_up_now_and_not_restored_later() {
    use std::os::windows::fs::OpenOptionsExt;
    let home = home_with_an_old_and_a_kept_backup("marker-held");
    rollback::prepare_restore(&home, OLD, "0.4.1", Some(PAGE)).unwrap();
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(marker(&home)).unwrap();
    assert!(matches!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Failed(RestoreFailure::Stopped(_))));
    drop(held);
    assert!(!rollback::state(&home).pending);
    fs::write(home.join("todos.json"), "written since").unwrap();
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Nothing);
    assert_eq!(todos(&home), "written since");
    assert!(!marker(&home).exists());
    rollback::prepare_restore(&home, OLD, "0.4.1", Some(PAGE)).unwrap();
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Restored(OLD.into()));
    let _ = fs::remove_dir_all(&home);
}

#[cfg(windows)]
#[test]
fn a_marker_held_for_a_moment_is_still_restored() {
    use std::os::windows::fs::OpenOptionsExt;
    let home = home_with_an_old_and_a_kept_backup("marker-held-briefly");
    rollback::prepare_restore(&home, OLD, "0.4.1", Some(PAGE)).unwrap();
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(marker(&home)).unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(80));
        drop(held);
    });
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Restored(OLD.into()));
    release.join().unwrap();
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn asking_again_without_success_does_not_bring_a_settled_marker_back() {
    let home = home_with_an_old_and_a_kept_backup("settled-then-asked");
    rollback::prepare_restore(&home, OLD, "0.4.1", Some(PAGE)).unwrap();
    note_progress(&home, 1, true);
    fs::create_dir_all(home.join(BACKUP_DIR).join("rollback-local-storage.json.tmp/in-the-way")).unwrap();
    assert!(rollback::prepare_restore(&home, OLD, "0.4.1", Some(PAGE)).is_err());
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Nothing);
    assert_eq!(todos(&home), "current todos");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn asking_again_forgets_an_outdated_note() {
    let home = home_with_a_noted_rollback("noted-then-asked");
    assert_eq!(rollback::apply_at_startup(&home, "0.4.2"), AtStartup::Nothing);
    prepare(&home, "0.4.0");
    let state = rollback::state(&home);
    assert!(state.pending && state.unfinished.is_none());
    assert_eq!(rollback::apply_at_startup(&home, "0.4.0"), AtStartup::Restored(OLD.into()));
    assert!(rollback::state(&home).unfinished.is_none());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn an_unfinished_rollback_can_still_be_settled_after_starting_the_same_version_again() {
    let home = home_with_a_noted_rollback("noted-same-version");
    age_the_note(&home, 23);
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Nothing);
    assert!(rollback::state(&home).unfinished.unwrap().local_storage.is_some());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_rollback_found_unfinished_at_this_start_counts_however_old_it_is() {
    let home = home_with_an_old_and_a_kept_backup("found-late");
    prepare(&home, "0.4.0");
    let mut pending: serde_json::Value = serde_json::from_str(&fs::read_to_string(marker(&home)).unwrap()).unwrap();
    pending["preparedAt"] = json!(1);
    fs::write(marker(&home), pending.to_string()).unwrap();
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::RollbackUnfinished("0.4.0".into()));
    assert!(rollback::state(&home).unfinished.is_some());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn an_ordinary_update_after_a_stuck_rollback_marker_keeps_the_current_data() {
    let home = home_with_an_old_and_a_kept_backup("stuck");
    prepare(&home, "0.4.0");
    assert_eq!(rollback::apply_at_startup(&home, "0.4.2"), AtStartup::RollbackUnfinished("0.4.0".into()));
    assert_eq!(todos(&home), "current todos");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn the_version_that_was_asked_for_restores_the_backup() {
    for (name, wanted) in [("target", "0.4.0"), ("target-v", "v0.4.0")] {
        let home = home_with_an_old_and_a_kept_backup(name);
        prepare(&home, wanted);
        assert_eq!(rollback::apply_at_startup(&home, "0.4.0"), AtStartup::Restored(OLD.into()));
        assert_eq!(todos(&home), "old todos");
        let state = rollback::state(&home);
        assert!(!state.pending && state.unfinished.is_none());
        let _ = fs::remove_dir_all(&home);
    }
}

#[test]
fn versions_that_only_know_the_id_can_read_the_marker() {
    #[derive(Deserialize)]
    struct IdOnly {
        id: String,
    }

    let home = home_with_an_old_and_a_kept_backup("id-only");
    prepare(&home, "0.4.0");
    let text = fs::read_to_string(marker(&home)).unwrap();
    assert_eq!(serde_json::from_str::<IdOnly>(&text).unwrap().id, OLD);
    let written: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!((&written["fromVersion"], &written["toVersion"]), (&json!("0.4.1"), &json!("0.4.0")));

    fs::write(marker(&home), json!({ "id": OLD }).to_string()).unwrap();
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Restored(OLD.into()));
    assert_eq!(todos(&home), "old todos");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn restoring_without_going_back_a_version_works_on_any_version() {
    let home = home_with_an_old_and_a_kept_backup("plain");
    rollback::prepare_restore(&home, OLD, "0.4.1", None).unwrap();
    assert!(rollback::state(&home).pending, "a window opened before the restart keeps holding the settings");
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Restored(OLD.into()));
    assert_eq!(todos(&home), "old todos");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_restore_cut_off_halfway_is_finished_on_the_next_start() {
    let home = home_with_an_old_and_a_kept_backup("cut-off");
    rollback::prepare_restore(&home, OLD, "0.4.1", None).unwrap();
    let cut_off = catch_unwind(AssertUnwindSafe(|| {
        store::apply_watched(&home, &mut |file| assert!(!file.ends_with("todos.json"), "the power goes out"), &fuyu_base::fs_write::write_one_of_many)
    }));
    assert!(cut_off.is_err());
    assert_eq!(fs::read_to_string(home.join("settings.json")).unwrap(), "old settings");
    assert_eq!(todos(&home), "current todos");

    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Restored(OLD.into()));
    assert_eq!(todos(&home), "old todos");
    assert!(!marker(&home).exists());
    assert!(!home.join(BACKUP_DIR).join(PROGRESS).exists());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_finished_restore_is_not_repeated_when_its_marker_could_not_be_removed() {
    let home = home_with_an_old_and_a_kept_backup("settled");
    rollback::prepare_restore(&home, OLD, "0.4.1", None).unwrap();
    note_progress(&home, 1, true);
    assert!(shown_as_pending(&home).is_null());
    fs::write(home.join("todos.json"), "written after the restore").unwrap();
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Nothing);
    assert_eq!(todos(&home), "written after the restore");
    assert!(!marker(&home).exists());

    rollback::prepare_restore(&home, OLD, "0.4.1", None).unwrap();
    assert_eq!(shown_as_pending(&home), OLD);
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Restored(OLD.into()));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_restore_that_keeps_being_cut_off_is_given_up() {
    let home = home_with_an_old_and_a_kept_backup("given-up");
    rollback::prepare_restore(&home, OLD, "0.4.1", None).unwrap();
    note_progress(&home, 3, false);
    assert!(matches!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Failed(_)));
    assert_eq!(todos(&home), "current todos");
    assert!(!marker(&home).exists());
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Nothing);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_file_that_cannot_be_replaced_ends_the_restore_and_is_reported_once() {
    let home = home_with_an_old_and_a_kept_backup("blocked");
    rollback::prepare_restore(&home, OLD, "0.4.1", None).unwrap();
    fs::remove_file(home.join("todos.json")).unwrap();
    fs::create_dir_all(home.join("todos.json/in-the-way")).unwrap();
    assert!(matches!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Failed(_)));
    assert!(!marker(&home).exists());
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Nothing);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn the_user_is_told_when_going_back_or_restoring_did_not_finish() {
    let unfinished = AtStartup::RollbackUnfinished("0.4.0".into());
    let zh = rollback::startup_reminder(&unfinished, Locale::Chinese).expect("reminder");
    assert!(zh.title.contains("0.4.0"));
    assert!(zh.detail.unwrap().contains("没有换成旧备份"));
    let en = rollback::startup_reminder(&unfinished, Locale::English).expect("reminder");
    assert!(en.title.contains("0.4.0") && en.title.is_ascii());
    let failed = rollback::startup_reminder(&AtStartup::Failed(RestoreFailure::Stopped("cut off".into())), Locale::Chinese).expect("reminder");
    assert!(failed.title.contains("恢复"));
    assert_ne!(failed.id, zh.id);
    for quiet in [AtStartup::Nothing, AtStartup::Restored(OLD.into())] {
        assert!(rollback::startup_reminder(&quiet, Locale::English).is_none());
    }
}

#[test]
fn the_backup_picked_for_going_back_outlives_the_one_made_to_protect_the_current_data() {
    let home = home_whose_oldest_of_three_backups_is("picked");
    protective_backup(&home, 24);
    assert_eq!(kept_ids(&home).len(), KEEP + 1);
    prepare(&home, "0.4.0");
    assert_eq!(rollback::apply_at_startup(&home, "0.4.0"), AtStartup::Restored(OLD.into()));
    assert_eq!(todos(&home), "old todos");
    assert_eq!(kept_ids(&home).len(), KEEP, "the extra one goes once the restore is done");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn the_picked_backup_is_still_there_when_the_power_goes_out_before_it_is_marked() {
    let home = home_whose_oldest_of_three_backups_is("unmarked");
    protective_backup(&home, 24);
    ordinary_backup(&home, 25);
    protective_backup(&home, 26);
    assert!(kept_ids(&home).contains(&OLD.to_owned()));
    prepare(&home, "0.4.0");
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::RollbackUnfinished("0.4.0".into()));
    assert!(kept_ids(&home).contains(&OLD.to_owned()), "going back can be tried again");
    for day in 27..30 {
        ordinary_backup(&home, day);
    }
    assert_eq!(kept_ids(&home).len(), KEEP, "a rollback that was dropped does not hold on to it for good");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_backup_waiting_to_be_restored_is_not_cleared_by_newer_ones() {
    let home = home_whose_oldest_of_three_backups_is("waiting");
    rollback::prepare_restore(&home, OLD, "0.4.1", None).unwrap();
    for day in 24..28 {
        ordinary_backup(&home, day);
    }
    assert_eq!(kept_ids(&home).len(), KEEP + 1);
    let cut_off = catch_unwind(AssertUnwindSafe(|| store::apply_watched(&home, &mut |_| panic!("the power goes out"), &fuyu_base::fs_write::write_one_of_many)));
    assert!(cut_off.is_err());
    ordinary_backup(&home, 28);
    assert_eq!(rollback::apply_at_startup(&home, "0.4.1"), AtStartup::Restored(OLD.into()));
    assert_eq!(todos(&home), "old todos");
    assert_eq!(kept_ids(&home).len(), KEEP);
    let _ = fs::remove_dir_all(&home);
}

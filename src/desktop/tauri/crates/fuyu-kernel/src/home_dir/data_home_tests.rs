use super::{move_to, target};
use crate::home_dir::migration::{State, STATE_FILE};
use fuyu_base::home_dir::{lock::LOCK_FILE, pointed_home, Source, POINTER_FILE};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-data-home-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn state(dir: &Path) -> State {
    serde_json::from_str(&fs::read_to_string(dir.join(STATE_FILE)).unwrap()).unwrap()
}

fn lock_text(computer: &str) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    serde_json::json!({ "computer": computer, "pid": 1, "at": now }).to_string()
}

#[test]
fn moving_copies_the_data_points_at_it_and_keeps_the_old_folder() {
    let root = temp("move");
    let (from, app_data, to) = (root.join("from"), root.join("app"), root.join("to"));
    fs::create_dir_all(from.join("plugins").join("a")).unwrap();
    fs::write(from.join("todos.json"), "mine").unwrap();
    fs::write(from.join("plugins").join("a").join("x.txt"), "x").unwrap();
    fs::write(from.join(LOCK_FILE), "{}").unwrap();
    fs::write(from.join(POINTER_FILE), "{}").unwrap();
    let typed = format!("  {}  ", to.display());

    move_to(&from, &app_data, &to, Some(&typed)).unwrap();

    assert_eq!(fs::read_to_string(to.join("todos.json")).unwrap(), "mine");
    assert!(to.join("plugins").join("a").join("x.txt").is_file());
    assert!(!to.join(LOCK_FILE).exists() && !to.join(POINTER_FILE).exists());
    assert_eq!(fs::read_to_string(from.join("todos.json")).unwrap(), "mine");
    let moved = state(&to);
    assert_eq!(moved.from, Some(from.display().to_string()));
    assert!(!moved.hooks && moved.todos);
    assert_eq!(pointed_home(&fs::read_to_string(app_data.join(POINTER_FILE)).unwrap()), Some(to.clone()));

    let back = root.join("default");
    move_to(&to, &app_data, &back, None).unwrap();
    assert!(!app_data.join(POINTER_FILE).exists());
    assert_eq!(fs::read_to_string(back.join("todos.json")).unwrap(), "mine");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_folder_with_data_or_held_by_another_computer_is_not_overwritten() {
    let root = temp("occupied");
    let (from, app_data, to) = (root.join("from"), root.join("app"), root.join("to"));
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&to).unwrap();
    fs::write(from.join("todos.json"), "mine").unwrap();
    fs::write(to.join("todos.json"), "synced").unwrap();
    let typed = to.display().to_string();

    fs::write(to.join(LOCK_FILE), lock_text("another-computer-for-this-test")).unwrap();
    assert_eq!(move_to(&from, &app_data, &to, Some(&typed)).unwrap_err().code(), "home.inUse");
    assert!(!app_data.join(POINTER_FILE).exists() && !to.join(STATE_FILE).exists());

    fs::remove_file(to.join(LOCK_FILE)).unwrap();
    move_to(&from, &app_data, &to, Some(&typed)).unwrap();
    assert_eq!(fs::read_to_string(to.join("todos.json")).unwrap(), "synced");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_failed_copy_leaves_the_pointer_and_the_old_data_alone() {
    let root = temp("failed");
    let (from, app_data) = (root.join("from"), root.join("app"));
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&app_data).unwrap();
    fs::write(from.join("todos.json"), "mine").unwrap();
    fs::write(app_data.join(POINTER_FILE), "before").unwrap();
    fs::write(root.join("blocker"), "a file").unwrap();
    let to = root.join("blocker").join("home");

    assert_eq!(move_to(&from, &app_data, &to, Some(&to.display().to_string())).unwrap_err().code(), "home.copy");
    assert_eq!(fs::read_to_string(app_data.join(POINTER_FILE)).unwrap(), "before");
    assert_eq!(fs::read_to_string(from.join("todos.json")).unwrap(), "mine");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_target_is_refused_for_env_portable_and_relative_paths() {
    let home = std::env::temp_dir().join("fuyu-data-home-now");
    let there = std::env::temp_dir().join("elsewhere").display().to_string();
    assert_eq!(target(Some(&there), &home, Source::Env).unwrap_err().code(), "home.envSet");
    assert_eq!(target(Some(&there), &home, Source::Portable).unwrap_err().code(), "home.portable");
    assert_eq!(target(Some("relative"), &home, Source::Default).unwrap_err().code(), "home.notAbsolute");
    assert_eq!(target(Some(&there), &home, Source::Default).unwrap(), std::env::temp_dir().join("elsewhere"));
}

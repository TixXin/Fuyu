use super::{before_start, copy_markdown, hooks_point_elsewhere, run_after_start, should_reinstall_hooks, write_state, State, STATE_FILE, TODO_DIR};
use fuyu_base::home_dir::Source;
use std::fs;

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-home-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn state(dir: &std::path::Path) -> State {
    serde_json::from_str(&fs::read_to_string(dir.join(STATE_FILE)).unwrap()).unwrap()
}

#[test]
fn the_app_data_folder_is_copied_into_a_new_home_and_kept() {
    let root = temp("copy");
    let app_data = root.join("app");
    let home = root.join(".fuyu");
    fs::create_dir_all(app_data.join("plugins").join("a")).unwrap();
    fs::write(app_data.join("todos.json"), "{}").unwrap();
    fs::write(app_data.join("plugins").join("a").join("x.txt"), "x").unwrap();
    fs::write(app_data.join("home.json"), "{}").unwrap();
    fs::create_dir_all(app_data.join("lyrics-cache")).unwrap();

    before_start(&app_data, &home).unwrap();

    assert_eq!(fs::read_to_string(home.join("todos.json")).unwrap(), "{}");
    assert!(home.join("plugins").join("a").join("x.txt").exists());
    assert!(!home.join("home.json").exists());
    assert!(!home.join("lyrics-cache").exists());
    assert!(app_data.join("todos.json").exists());
    let copied = state(&home);
    assert!(copied.from.is_some() && !copied.hooks && !copied.todos);
    assert!(!root.join(".fuyu.migrating").exists());

    fs::write(app_data.join("todos.json"), "changed").unwrap();
    before_start(&app_data, &home).unwrap();
    assert_eq!(fs::read_to_string(home.join("todos.json")).unwrap(), "{}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_home_that_has_data_already_is_used_as_it_is() {
    let root = temp("adopt");
    let app_data = root.join("app");
    let home = root.join("sync");
    fs::create_dir_all(&app_data).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(app_data.join("todos.json"), "old").unwrap();
    fs::write(home.join("settings.json"), "synced").unwrap();

    before_start(&app_data, &home).unwrap();

    assert!(!home.join("todos.json").exists());
    let adopted = state(&home);
    assert!(adopted.from.is_none() && !adopted.hooks && !adopted.todos);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_new_install_starts_with_an_empty_home() {
    let root = temp("new");
    let home = root.join(".fuyu");
    before_start(&root.join("missing"), &home).unwrap();
    let fresh = state(&home);
    assert!(fresh.hooks && fresh.todos);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn hooks_are_reinstalled_when_the_home_is_not_where_they_were_installed() {
    let root = std::env::temp_dir();
    let default = root.join("me").join(".fuyu");
    let portable = root.join("usb").join("data");
    let copied: State = serde_json::from_str(r#"{ "at": 1, "hooks": true, "todos": true }"#).unwrap();
    assert!(copied.hooks_home.is_none());
    assert!(!hooks_point_elsewhere(&copied, &default, Some(&default)));
    assert!(hooks_point_elsewhere(&copied, &portable, Some(&default)));
    assert!(hooks_point_elsewhere(&copied, &portable, None));
    let recorded = State { hooks_home: Some(portable.display().to_string()), ..copied };
    assert!(!hooks_point_elsewhere(&recorded, &portable, Some(&default)));
    assert!(hooks_point_elsewhere(&recorded, &root.join("other-drive").join("data"), Some(&default)));
    assert!(hooks_point_elsewhere(&recorded, &default, Some(&default)));
    assert!(serde_json::to_string(&recorded).unwrap().contains("\"hooksHome\""));
}

#[test]
fn only_markdown_that_is_not_there_yet_is_copied() {
    let root = temp("md");
    let from = root.join("FocuSD");
    let to = root.join("todo");
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&to).unwrap();
    fs::write(from.join("2026-11-01.md"), "a").unwrap();
    fs::write(from.join("2026-11-02.md"), "b").unwrap();
    fs::write(from.join("notes.txt"), "c").unwrap();
    fs::write(to.join("2026-11-02.md"), "kept").unwrap();

    assert_eq!(copy_markdown(&from, &to).unwrap(), 1);
    assert_eq!(fs::read_to_string(to.join("2026-11-02.md")).unwrap(), "kept");
    assert!(!to.join("notes.txt").exists());
    assert_eq!(copy_markdown(&root.join("missing"), &to).unwrap(), 0);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn env_home_skips_automatic_hook_reinstall_and_keeps_hooks_home_untouched() {
    let root = temp("env-after-start");
    let default = root.join("default-fuyu");
    let env_home = root.join("env-fuyu");
    let legacy_md = root.join("legacy-md");
    fs::create_dir_all(&env_home).unwrap();
    fs::create_dir_all(&legacy_md).unwrap();
    fs::write(legacy_md.join("2026-12-07.md"), "daily").unwrap();

    write_state(&env_home, &State { from: Some("old".into()), at: 1, hooks: false, todos: false, hooks_home: None }).unwrap();
    assert!(!should_reinstall_hooks(&state(&env_home), &env_home, Some(&default), Source::Env));

    let mut called = 0usize;
    run_after_start(&env_home, Some(&default), Source::Env, Some(&legacy_md), || {
        called += 1;
        Ok(true)
    });
    assert_eq!(called, 0);
    assert!(env_home.join(TODO_DIR).join("2026-12-07.md").is_file());
    let after = state(&env_home);
    assert!(!after.hooks && after.todos && after.hooks_home.is_none());

    let original_hooks_home = default.display().to_string();
    write_state(
        &env_home,
        &State { from: None, at: 2, hooks: true, todos: true, hooks_home: Some(original_hooks_home.clone()) },
    )
    .unwrap();
    run_after_start(&env_home, Some(&default), Source::Env, None, || {
        called += 1;
        Ok(true)
    });
    assert_eq!(called, 0);
    let preserved = state(&env_home);
    assert!(preserved.hooks && preserved.hooks_home.as_deref() == Some(original_hooks_home.as_str()));

    let portable = root.join("portable-data");
    fs::create_dir_all(&portable).unwrap();
    write_state(
        &portable,
        &State { from: None, at: 3, hooks: true, todos: true, hooks_home: Some(original_hooks_home) },
    )
    .unwrap();
    assert!(should_reinstall_hooks(&state(&portable), &portable, Some(&default), Source::Portable));
    run_after_start(&portable, Some(&default), Source::Portable, None, || {
        called += 1;
        Ok(true)
    });
    assert_eq!(called, 1);
    let moved = state(&portable);
    assert!(moved.hooks && moved.hooks_home.as_deref() == Some(portable.display().to_string().as_str()));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_copy_that_was_cut_off_starts_over_and_misses_nothing() {
    let root = temp("cut-off");
    let app_data = root.join("app");
    let home = root.join(".fuyu");
    let staged = root.join(".fuyu.migrating");
    fs::create_dir_all(app_data.join("plugins").join("a")).unwrap();
    fs::write(app_data.join("todos.json"), "all of it").unwrap();
    fs::write(app_data.join("settings.json"), "{}").unwrap();
    fs::write(app_data.join("plugins").join("a").join("x.txt"), "x").unwrap();
    fs::create_dir_all(staged.join("plugins")).unwrap();
    fs::write(staged.join("todos.json"), "all").unwrap();
    fs::write(staged.join("deleted-since.json"), "old").unwrap();

    before_start(&app_data, &home).unwrap();

    assert_eq!(fs::read_to_string(home.join("todos.json")).unwrap(), "all of it");
    assert!(home.join("settings.json").is_file() && home.join("plugins").join("a").join("x.txt").is_file());
    assert!(!home.join("deleted-since.json").exists() && !staged.exists());
    assert_eq!(fs::read_to_string(app_data.join("todos.json")).unwrap(), "all of it");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_copy_that_fails_keeps_the_old_data_and_works_the_next_time() {
    let root = temp("retry");
    let app_data = root.join("app");
    let parent = root.join("parent");
    let home = parent.join(".fuyu");
    fs::create_dir_all(&app_data).unwrap();
    fs::write(app_data.join("todos.json"), "mine").unwrap();
    fs::write(&parent, "a file, not a folder").unwrap();

    assert!(before_start(&app_data, &home).is_err());
    assert_eq!(fs::read_to_string(app_data.join("todos.json")).unwrap(), "mine");
    assert!(!app_data.join(STATE_FILE).exists());

    fs::remove_file(&parent).unwrap();
    before_start(&app_data, &home).unwrap();
    assert_eq!(fs::read_to_string(home.join("todos.json")).unwrap(), "mine");
    assert_eq!(state(&home).from, Some(app_data.display().to_string()));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn hooks_that_could_not_be_reinstalled_are_tried_again_without_copying_the_todos_twice() {
    let root = temp("hooks-retry");
    let home = root.join(".fuyu");
    let legacy = root.join("FocuSD");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("2026-11-01.md"), "a").unwrap();
    fs::write(home.join(STATE_FILE), r#"{ "from": "old", "at": 1 }"#).unwrap();

    run_after_start(&home, Some(&home), Source::Default, Some(&legacy), || Err("busy".into()));
    let failed = state(&home);
    assert!(!failed.hooks && failed.todos && failed.hooks_home.is_none());
    assert_eq!(fs::read_to_string(home.join(TODO_DIR).join("2026-11-01.md")).unwrap(), "a");

    fs::remove_file(home.join(TODO_DIR).join("2026-11-01.md")).unwrap();
    run_after_start(&home, Some(&home), Source::Default, Some(&legacy), || Ok(true));
    let done = state(&home);
    assert!(done.hooks && done.hooks_home == Some(home.display().to_string()));
    assert!(!home.join(TODO_DIR).join("2026-11-01.md").exists());
    let _ = fs::remove_dir_all(&root);
}

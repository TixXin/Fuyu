use super::*;

fn saved(data: &Path) -> Record {
    serde_json::from_slice(&fs::read(data.join("backups/legacy-sources/sources.json")).unwrap()).unwrap()
}

#[test]
fn returning_to_the_old_app_preserves_both_choices_until_the_user_decides() {
    let old = tempfile::tempdir().unwrap();
    let new = tempfile::tempdir().unwrap();
    let install = Install { asked: Some(old.path().to_string_lossy().into_owned()), ..Install::default() };
    let todo = old.path().join("todos.json");
    let current = new.path().join("engine/data/todos.json");
    fs::create_dir_all(current.parent().unwrap()).unwrap();
    fs::write(&current, "[3]").unwrap();
    fs::write(&todo, "[1]").unwrap();
    assert!(record(&install, new.path()).unwrap().is_empty());
    fs::write(&todo, "[2]").unwrap();
    for _ in 0..2 {
        assert_eq!(record(&install, new.path()).unwrap(), BTreeSet::from(["todos.json".to_owned()]));
        let state = saved(new.path());
        assert_eq!(state.original["todos.json"].sha256, files::sha256(b"[1]"));
        let hash = &state.latest["todos.json"].sha256;
        let copy = new.path().join("backups/legacy-sources/contents").join(hash);
        assert_eq!(fs::read_to_string(copy).unwrap(), "[2]");
        assert_eq!(fs::read_to_string(&current).unwrap(), "[3]");
        assert_eq!(fs::read_to_string(&todo).unwrap(), "[2]");
    }
}

#[test]
fn portable_user_data_including_nested_plugin_files_must_be_verified_before_the_first_mark() {
    let program = tempfile::tempdir().unwrap();
    let install = Install { program: Some(program.path().to_owned()), knows_portable: true, ..Install::default() };
    fs::write(program.path().join("fuyu-portable.txt"), "").unwrap();
    let data = program.path().join("data");
    fs::create_dir_all(data.join("plugins-v3/data/test")).unwrap();
    fs::write(data.join("plugins-v3/data/test/value"), "mine").unwrap();
    fs::write(data.join("todos.json"), "[]").unwrap();
    let root = data.join("backups/legacy-sources");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("contents"), "blocked").unwrap();
    assert!(record(&install, &data).is_err());
    assert!(!root.join(RECORD).exists());
    fs::remove_file(root.join("contents")).unwrap();
    assert!(record(&install, &data).unwrap().is_empty());
    let copy = saved(&data);
    assert!(copy.portable);
    for name in ["todos.json", "plugins-v3/data/test/value"] {
        let hash = &copy.original[name].sha256;
        assert_eq!(fs::read(root.join("contents").join(hash)).unwrap(), fs::read(data.join(name)).unwrap());
    }
}

#[test]
fn web_changes_are_kept_per_key_without_a_settings_file() {
    let home = tempfile::tempdir().unwrap();
    let new = tempfile::tempdir().unwrap();
    let web = home.path().join("web");
    let database = web.join("Default/LocalStorage");
    fs::create_dir_all(database.parent().unwrap()).unwrap();
    let install = Install { app_data: Some(home.path().to_owned()), web_data: Some(web), ..Install::default() };
    let write = |value: &str| crate::tests::sqlite_store(&database, OLD_ORIGIN, &[("fuyu-quick-launch", value)]);
    write("[1]");
    assert!(record(&install, new.path()).unwrap().is_empty());
    fs::remove_file(&database).unwrap();
    write("[2]");
    let changes = record(&install, new.path()).unwrap();
    assert_eq!(changes, BTreeSet::from(["web/fuyu-quick-launch".to_owned()]));
    let hash = files::sha256(b"[2]");
    assert_eq!(fs::read_to_string(new.path().join("backups/legacy-sources/contents").join(hash)).unwrap(), "[2]");
}

#[test]
fn top_level_sync_local_api_and_token_history_files_are_backed_up_and_tracked() {
    let program = tempfile::tempdir().unwrap();
    let install = Install { program: Some(program.path().to_owned()), knows_portable: true, ..Install::default() };
    fs::write(program.path().join("fuyu-portable.txt"), "").unwrap();
    let data = program.path().join("data");
    fs::create_dir_all(data.join("sync-state")).unwrap();
    let entries = [
        ("local-api.json", r#"{"enabled":true}"#),
        ("agent-token-history.json", r#"{"days":{}}"#),
        ("sync-config.json", r#"{"mode":"folder"}"#),
        ("sync-device.json", r#"{"id":"dev-1"}"#),
        ("sync-encrypted.json", r#"{}"#),
        ("sync-lan-peers.json", r#"[]"#),
        ("sync-state/state.json", r#"{"v":1}"#),
    ];
    for (name, body) in entries {
        fs::write(data.join(name), body).unwrap();
    }
    assert!(record(&install, &data).unwrap().is_empty());
    let copy = saved(&data);
    assert!(copy.portable);
    for (name, _) in entries {
        assert!(copy.original.contains_key(name), "{name}");
    }
    fs::write(data.join("sync-config.json"), r#"{"mode":"webdav"}"#).unwrap();
    assert_eq!(record(&install, &data).unwrap(), BTreeSet::from(["sync-config.json".to_owned()]));
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn unrelated_non_utf8_top_level_entries_do_not_block_portable_backup() {
    #[cfg(windows)]
    let bad_name = {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        OsString::from_wide(&[u16::from(b'x'), 0xD800])
    };
    #[cfg(target_os = "linux")]
    let bad_name = {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(b"unrelated-\xff.txt".to_vec())
    };

    let program = tempfile::tempdir().unwrap();
    let install = Install { program: Some(program.path().to_owned()), knows_portable: true, ..Install::default() };
    fs::write(program.path().join("fuyu-portable.txt"), "").unwrap();
    let data = program.path().join("data");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("todos.json"), "[]").unwrap();
    fs::write(data.join(bad_name), "x").unwrap();
    assert!(record(&install, &data).unwrap().is_empty());
    assert!(saved(&data).portable);
}

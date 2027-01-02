use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn missing_or_unreadable_web_storage_with_synced_settings_is_incomplete() {
    let computer = Computer::new();
    computer.settings("me/.fuyu", &[("fuyu-locale", "en")]);
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), None).unwrap();
    let legacy = kernel.service::<LegacyV1>();
    let ask = || legacy.settings(caller("@a/one"), Wanted::default());
    let without = ask().await.unwrap();
    assert!(!without.complete && without.values.len() == 1);
    computer.write("webview/Default/LocalStorage", "not a database");
    let broken = ask().await.unwrap();
    assert!(!broken.complete && broken.values.len() == 1);
}

fn install_snapshot(computer: &Computer, pairs: &[(&str, &str)]) {
    let keys: BTreeMap<String, String> = pairs.iter().map(|(key, value)| ((*key).into(), (*value).into())).collect();
    let request = crate::backup::Request {
        from_version: "0.4.2",
        to_version: "0.5.0",
        now_ms: 4_000_000_000_000,
        local_storage: &keys,
        replaced: &[],
        limits: crate::backup::Limits::default(),
    };
    crate::backup::create(&computer.at("me/.fuyu"), &request).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_snapshot_of_settings_alone_does_not_pass_for_everything() {
    let computer = Computer::new();
    computer.settings("me/.fuyu", &[("fuyu-locale", "en"), ("fuyu-daily-widgets", "{}")]);
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), None).unwrap();
    let legacy = kernel.service::<LegacyV1>();
    install_snapshot(&computer, &[("fuyu-locale", "en"), ("fuyu-daily-widgets", "{}")]);
    let missing = legacy.settings(caller("@a/one"), wanted(&["fuyu-quick-launch"])).await.unwrap();
    assert!(!missing.complete && missing.values.is_empty());
    computer.write("webview/Default/LocalStorage", "not a database");
    let part = legacy.settings(caller("@a/one"), Wanted::default()).await.unwrap();
    assert!(!part.complete && part.values.len() == 2, "{part:?}");
    let host = crate::legacy::host_settings(&computer.install(), &["fuyu-daily-widgets"]).unwrap().unwrap();
    assert_eq!(host.get("fuyu-daily-widgets").map(String::as_str), Some("{}"));
    fs::remove_dir_all(computer.at("me/.fuyu/backups")).unwrap();
    install_snapshot(&computer, &[("fuyu-locale", "en"), ("fuyu-daily-widgets", "{}"), ("fuyu-quick-launch", "[]")]);
    let whole = legacy.settings(caller("@a/one"), Wanted::default()).await.unwrap();
    assert!(whole.complete && whole.values.len() == 3, "{whole:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_settings_file_is_not_taken_for_a_clean_computer() {
    let computer = Computer::new();
    computer.write("me/.fuyu/settings.json", "{broken");
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), None).unwrap();
    let legacy = kernel.service::<LegacyV1>();
    let ask = || legacy.settings(caller("@a/one"), Wanted::default());
    assert!(!ask().await.unwrap().complete);
    computer.web(&[("fuyu-locale", "en")]);
    let read = ask().await.unwrap();
    assert!(read.complete && read.values.len() == 1, "{read:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_after_the_first_write_finishes_only_the_interrupted_pair() {
    let computer = Computer::new();
    let old = Arc::new(MemoryVault::default());
    let service = format!("{SPACE}translation");
    old.write(&service, "custom", "sample").unwrap();
    old.write(&service, "custom-key-origins", "[]").unwrap();
    let (keys, new) = keys(&computer, old);
    new.mark_carried(AI_SERVICES, "moving-translation", "custom").unwrap();
    new.set(AI_SERVICES, "custom", "sample").unwrap();
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), Some(keys)).unwrap();
    let legacy = kernel.service::<LegacyV1>();
    assert_eq!(legacy.adopt_secrets(caller(AI_SERVICES), ()).await.unwrap(), ["custom-key-origins"]);
    assert_eq!(new.get(AI_SERVICES, None, "custom-key-origins").unwrap(), "[]");
    assert!(new.was_carried(AI_SERVICES, "translation", "custom").unwrap());
    assert!(legacy.adopt_secrets(caller(AI_SERVICES), ()).await.unwrap().is_empty());
}

#[test]
fn a_broken_desktop_needs_its_own_mirror_or_a_valid_install_snapshot() {
    let computer = Computer::new();
    let key = "fuyu-desktop-widgets";
    let read = || crate::legacy::host_settings(&computer.install(), &[key]);
    computer.write("me/.fuyu/settings.json", "{");
    computer.web(&[("fuyu-locale", "en")]);
    assert!(read().is_err());
    install_snapshot(&computer, &[(key, r#"{"widgets":[]}"#)]);
    assert_eq!(read().unwrap().unwrap()[key], r#"{"widgets":[]}"#);
    computer.settings("me/.fuyu", &[(key, "{")]);
    assert_eq!(read().unwrap().unwrap()[key], r#"{"widgets":[]}"#);
}

#[test]
fn a_web_only_install_keeps_its_language_layout_and_market_choices() {
    let computer = Computer::new();
    let roster = r#"[{"id":"@fuyu/stock","enabled":false},{"id":"@sample/local","enabled":true}]"#;
    computer.web(&[("fuyu-locale", "en-US"), ("fuyu-custom-panels", "{}"), ("fuyu-market-plugins", roster)]);
    let before = computer.everything();
    let install = computer.install();
    assert_eq!(install.home(), None);
    assert_eq!(crate::island::read_language(&install).unwrap(), Some("english"));
    assert_eq!(crate::legacy::host_settings(&install, &["fuyu-custom-panels"]).unwrap().unwrap()["fuyu-custom-panels"], "{}");
    let switches = crate::switches::read(&install).unwrap().unwrap();
    assert_eq!(switches.wanted("@fuyu/stock"), Some(false));
    assert!(switches.plugins().any(|entry| entry == ("@sample/local", true)));
    assert_eq!(before, computer.everything());
}

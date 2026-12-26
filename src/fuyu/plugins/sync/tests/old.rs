mod world;

use world::{TEST_PLUGIN, TestWorld};

#[test]
fn imports_legacy_files_and_secrets_once_readonly_and_retries_when_unreadable() {
    let old_home = "/old-fuyu-home";
    let world = TestWorld::default();
    world.legacy.set_home(old_home);
    world.legacy.put_secret(TEST_PLUGIN, "webdav-password");
    world
        .legacy
        .put_secret(TEST_PLUGIN, "encryption-data-key");

    let old_cfg = br#"{"version":1,"backend":"folder","folder":"/legacy/SyncDir","categories":["todos","links"]}"#;
    let old_dev = br#"{"deviceId":"legacy0000000001","createdAt":1700000000000}"#;
    let old_enc = br#"{"folder:/legacy/SyncDir":"0123456789ab"}"#;
    let old_peers = br#"{"version":1,"peers":[{"fingerprint":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","deviceId":"peer000000000001","name":"Laptop","pairedAt":1700000000000}],"clipPush":false}"#;
    let old_state = br#"{"syncedOnce":true,"lastSyncAt":1750000000000}"#;
    let old_todos_base = br#"{"entries":{},"tombstones":{}}"#;
    let old_settings_base = br#"{"entries":{"old":"ignored"},"tombstones":{}}"#;

    world
        .raw_fs
        .put(&format!("{old_home}/sync-config.json"), old_cfg.to_vec());
    world
        .raw_fs
        .put(&format!("{old_home}/sync-device.json"), old_dev.to_vec());
    world
        .raw_fs
        .put(&format!("{old_home}/sync-encrypted.json"), old_enc.to_vec());
    world.raw_fs.put(
        &format!("{old_home}/sync-lan-peers.json"),
        old_peers.to_vec(),
    );
    world.raw_fs.put(
        &format!("{old_home}/sync-state/state.json"),
        old_state.to_vec(),
    );
    world.raw_fs.put(
        &format!("{old_home}/sync-state/todos.json"),
        old_todos_base.to_vec(),
    );
    world.raw_fs.put(
        &format!("{old_home}/sync-state/settings.json"),
        old_settings_base.to_vec(),
    );

    world
        .fs
        .set_unreadable(&format!("{old_home}/sync-config.json"), true);
    let mut first_try = world.boot("en");
    assert!(!first_try.plugin().imported);
    let saved_after_fail = first_try.stop();

    world
        .fs
        .set_unreadable(&format!("{old_home}/sync-config.json"), false);
    let mut second_try = world.boot_with_state("en", saved_after_fail);
    assert!(second_try.plugin().imported);
    assert_eq!(
        second_try.plugin().status.device_id.as_deref(),
        Some("legacy0000000001")
    );
    assert_eq!(second_try.plugin().status.lan_peers_count, 1);

    assert_eq!(world.own_file("sync-config.json").unwrap(), old_cfg);
    assert_eq!(world.own_file("sync-device.json").unwrap(), old_dev);
    assert_eq!(world.own_file("sync-encrypted.json").unwrap(), old_enc);
    assert_eq!(world.own_file("sync-lan-peers.json").unwrap(), old_peers);
    assert_eq!(
        world.own_file("sync-state/state.json").unwrap(),
        old_state
    );
    assert_eq!(
        world.own_file("sync-state/todos.json").unwrap(),
        old_todos_base
    );
    assert!(world.own_file("sync-state/settings.json").is_none());

    assert_eq!(
        world.raw_fs.file(&format!("{old_home}/sync-config.json")).unwrap(),
        old_cfg
    );
    assert_eq!(
        world.raw_fs.file(&format!("{old_home}/sync-device.json")).unwrap(),
        old_dev
    );

    world.raw_fs.put(
        &format!("{old_home}/sync-device.json"),
        br#"{"deviceId":"changedlater00001","createdAt":1700000000000}"#.to_vec(),
    );
    let saved_ok = second_try.stop();
    let third = world.boot_with_state("en", saved_ok);
    assert_eq!(
        third.plugin().status.device_id.as_deref(),
        Some("legacy0000000001")
    );
}

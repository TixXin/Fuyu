mod fake;
#[path = "settings_patch/records.rs"]
mod records;

use std::{
    collections::BTreeMap,
    fs,
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use app_kernel::{News, Patience, SettingIssue, SettingsError, SettingsSnapshot, Status, Why};
use fake::{World, echo, lock};
use serde_json::{Value, json};
use tokio::{sync::oneshot, time::timeout};

const ID: &str = "@one/screens";
const FILE: &str = "kept/@one/screens/settings.json";
const FIELDS: &str = r#"
provides = ["echo/v1"]
commands = [
  { id = "open", title = { zh = "开", en = "Open" }, win_v_setting = "take" },
  { id = "list", title = { zh = "列出", en = "List" }, win_v_setting = "take" }
]
settings = [
  { key = "screen", kind = "text", default = "main", title = { zh = "屏幕", en = "Screen" } },
  { key = "layout", kind = "select", default = "auto", options_from = "layouts", depends_on = ["screen"], title = { zh = "布局", en = "Layout" } },
  { key = "size", kind = "number", min = 1, max = 4, title = { zh = "大小", en = "Size" } },
  { key = "take", kind = "toggle", default = false, title = { zh = "接管", en = "Take" } },
  { key = "rules", kind = "list", default = [], id_key = "id", unique_by = "name", max = 2, title = { zh = "规则", en = "Rules" }, item_fields = [
    { key = "id", kind = "text", title = { zh = "编号", en = "ID" } },
    { key = "name", kind = "text", title = { zh = "名称", en = "Name" } },
    { key = "width", kind = "number", min = 1, max = 5, title = { zh = "宽", en = "Width" } }
  ] }
]
"#;

fn values(value: Value) -> BTreeMap<String, Value> {
    serde_json::from_value(value).unwrap()
}

async fn running(runtime: &str) -> World {
    running_with(runtime, FIELDS).await
}

async fn running_with(runtime: &str, fields: &str) -> World {
    let world = World::new();
    world.fakes.script("echo", echo);
    install(&world, runtime, fields).await;
    world
}

async fn install(world: &World, runtime: &str, fields: &str) {
    let manifest = format!("runtime = \"{runtime}\"\n{fields}");
    let folder = world.package(ID, "1.0.0", "echo", &manifest);
    if runtime == "node" {
        world.fakes.node.store(true, Ordering::SeqCst);
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    world
        .kernel
        .install(folder, false, Patience::User)
        .await
        .unwrap();
    world.up(ID).await;
    lock(&world.news).clear();
}

async fn notifications(world: &World) -> Vec<Value> {
    world.call("echo/v1", "say", json!(0)).await.unwrap();
    lock(&world.fakes.heard)
        .iter()
        .filter_map(|(plugin, text)| {
            if &**plugin != ID {
                return None;
            }
            let message: Value = serde_json::from_str(text).unwrap();
            message.pointer("/settings/values").cloned()
        })
        .collect()
}

fn shortcuts(world: &World) -> usize {
    lock(&world.news)
        .iter()
        .filter(|n| matches!(n, News::Commands))
        .count()
}

fn stored(world: &World) -> Value {
    serde_json::from_slice(&fs::read(world.inside(FILE)).unwrap()).unwrap()
}

async fn save(
    world: &World,
    before: &SettingsSnapshot,
    edits: Value,
) -> Result<SettingsSnapshot, SettingsError> {
    world
        .kernel
        .patch_settings(ID, before, values(edits), Default::default())
        .await
}

#[tokio::test]
async fn both_runtimes_receive_one_whole_batch_and_no_empty_changes() {
    for runtime in ["rust", "node"] {
        let world = running(runtime).await;
        let kernel = &world.kernel;
        let first = kernel.settings_snapshot(ID).await.unwrap();
        let second = kernel.settings_snapshot(ID).await.unwrap();
        let edits = json!({"screen":"right", "layout":"two", "take":true});
        let saved = save(&world, &first, edits.clone()).await.unwrap();
        assert_eq!(stored(&world), edits);
        let whole = json!({"screen":"right", "layout":"two", "size":null, "take":true, "rules":[]});
        assert_eq!(json!(saved.values()), whole);
        assert_eq!(
            save(&world, &second, json!({"size":2})).await.unwrap_err(),
            SettingsError::Conflict
        );
        save(&world, &saved, edits).await.unwrap();
        kernel
            .patch_settings(ID, &saved, BTreeMap::new(), ["size".into()].into())
            .await
            .unwrap();
        save(&world, &saved, json!({})).await.unwrap();
        assert_eq!(notifications(&world).await, [whole]);
        assert_eq!(shortcuts(&world), 1);
        assert_eq!(kernel.settings(ID).unwrap(), *saved.values());
        kernel.close().await;
    }
}

#[tokio::test]
async fn a_plugin_writes_only_over_the_values_it_has_seen() {
    let world = running("rust").await;
    let kernel = &world.kernel;
    let write = |seen: Value, set: Value| {
        kernel.patch_own_settings(ID, values(seen), values(set), Default::default())
    };
    write(json!({"screen":"main", "size":null}), json!({"screen":"left", "size":2})).await.unwrap();
    assert_eq!(stored(&world), json!({"screen":"left", "size":2}));
    for seen in [json!({"screen":"main"}), json!({})] {
        let refused = write(seen, json!({"screen":"right"})).await;
        assert_eq!(refused.unwrap_err(), SettingsError::Conflict);
    }
    let refused = write(json!({"size":2.0}), json!({"size":9})).await;
    assert_eq!(
        refused.unwrap_err(),
        SettingsError::Invalid { key: "size".into(), reason: SettingIssue::InvalidValue }
    );
    let refused = write(json!({}), json!({"nothing":1})).await;
    assert_eq!(
        refused.unwrap_err(),
        SettingsError::Invalid { key: "nothing".into(), reason: SettingIssue::Undeclared }
    );
    kernel
        .patch_own_settings(ID, values(json!({"size":2.0})), BTreeMap::new(), ["size".into()].into())
        .await
        .unwrap();
    assert_eq!(stored(&world), json!({"screen":"left"}));
    kernel.close().await;
}

#[tokio::test]
async fn simultaneous_drafts_have_exactly_one_winner() {
    let world = running("rust").await;
    let a = world.kernel.settings_snapshot(ID).await.unwrap();
    let b = world.kernel.settings_snapshot(ID).await.unwrap();
    let left = json!({"screen":"left", "layout":"one"});
    let right = json!({"screen":"right", "layout":"two"});
    let result = tokio::join!(
        save(&world, &a, left.clone()),
        save(&world, &b, right.clone())
    );
    let winner = match result {
        (Ok(_), Err(SettingsError::Conflict)) => left,
        (Err(SettingsError::Conflict), Ok(_)) => right,
        other => panic!("unexpected outcome {other:?}"),
    };
    assert_eq!(stored(&world), winner);
    assert_eq!(notifications(&world).await.len(), 1);
    let fresh = world.kernel.settings_snapshot(ID).await.unwrap();
    save(&world, &fresh, json!({"size":3})).await.unwrap();
    assert_eq!(stored(&world)["screen"], winner["screen"]);
    assert_eq!(stored(&world)["size"], 3);
}

#[tokio::test]
async fn an_explicit_default_and_a_reset_invalidate_old_drafts_even_when_the_display_is_identical()
{
    let world = running("rust").await;
    let k = &world.kernel;
    let empty = k.settings_snapshot(ID).await.unwrap();
    let explicit = save(&world, &empty, json!({"screen":"main"}))
        .await
        .unwrap();
    assert_eq!(empty.values(), explicit.values());
    assert!(!empty.is_set("screen"));
    assert!(explicit.is_set("screen"));
    assert_eq!(stored(&world), json!({"screen":"main"}));
    assert_eq!(
        save(&world, &empty, json!({"size":2})).await.unwrap_err(),
        SettingsError::Conflict
    );
    let cleared = k
        .patch_settings(ID, &explicit, BTreeMap::new(), ["screen".into()].into())
        .await
        .unwrap();
    assert_eq!(cleared.values(), empty.values());
    assert!(!cleared.is_set("screen"));
    assert_eq!(stored(&world), json!({}));
    for stale in [&explicit, &empty] {
        assert_eq!(
            save(&world, stale, json!({"size":2})).await.unwrap_err(),
            SettingsError::Conflict
        );
    }
    assert!(k.adopt(ID, "screen", json!("main")).unwrap());
    assert_eq!(
        save(&world, &cleared, json!({"size":2})).await.unwrap_err(),
        SettingsError::Conflict
    );
    let again = k.settings_snapshot(ID).await.unwrap();
    k.set(ID, "screen", None).unwrap();
    assert_eq!(
        save(&world, &again, json!({"size":2})).await.unwrap_err(),
        SettingsError::Conflict
    );
}

#[tokio::test]
async fn invalid_values_and_ambiguous_operations_leave_every_key_and_notification_alone() {
    let world = running("rust").await;
    let k = &world.kernel;
    let before = k.settings_snapshot(ID).await.unwrap();
    for (key, value) in [
        ("size", json!(5)),
        ("size", json!("2")),
        ("size", Value::Null),
        ("layout", json!({"value":"two"})),
        ("screen", json!(false)),
    ] {
        let mut edits = json!({"take":true, "screen":"right", "layout":"two"});
        edits[key] = value;
        assert_eq!(
            save(&world, &before, edits).await.unwrap_err(),
            SettingsError::Invalid {
                key: key.into(),
                reason: SettingIssue::InvalidValue,
            }
        );
    }
    let both = k.patch_settings(
        ID,
        &before,
        values(json!({"take":true})),
        ["take".into()].into(),
    );
    assert_eq!(
        both.await.unwrap_err(),
        SettingsError::Invalid {
            key: "take".into(),
            reason: SettingIssue::Overlap,
        }
    );
    let big = json!({"screen":"x".repeat(512 << 10), "take":true});
    assert!(
        matches!(save(&world, &before, big).await, Err(SettingsError::TooLarge { bytes, limit }) if bytes > limit && limit == 512 << 10)
    );
    assert!(!world.inside(FILE).exists());
    assert_eq!(shortcuts(&world), 0);
    assert!(notifications(&world).await.is_empty());
    assert!(
        save(&world, &before, json!({"size":2}))
            .await
            .unwrap()
            .is_set("size")
    );
}

#[tokio::test]
async fn records_remain_objects_and_a_reset_removes_only_its_named_key() {
    let world = running("rust").await;
    let path = world.inside(FILE);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        br#"{"retired":{"id":7},"screen":"left","size":null}"#,
    )
    .unwrap();
    let before = world.kernel.settings_snapshot(ID).await.unwrap();
    assert!(!before.values().contains_key("retired"));
    assert!(before.is_set("size"));
    let row = json!({"id":"a", "name":"One", "width":2});
    for bad in [
        json!([row, {"id":"a","name":"Two","width":1}]),
        json!([row, {"id":"b","name":"One","width":2}]),
        json!([{"id":"b","name":"Two","width":6}]),
        json!([{"id":"b","name":"Two","width":2,"other":1}]),
        json!(["a"]),
    ] {
        let edits = json!({"rules":bad, "take":true});
        assert!(
            matches!(save(&world, &before, edits).await, Err(SettingsError::Invalid { key, .. }) if key == "rules")
        );
    }
    let rows = json!([row, {"id":"b", "name":"Two", "width":1}]);
    let saved = world
        .kernel
        .patch_settings(
            ID,
            &before,
            values(json!({"rules":rows})),
            ["screen".into()].into(),
        )
        .await
        .unwrap();
    assert_eq!(
        stored(&world),
        json!({"retired":{"id":7}, "size":null, "rules":rows})
    );
    assert_eq!(saved.values()["screen"], "main");
    assert_eq!(saved.values()["rules"], rows);
    assert_eq!(notifications(&world).await, [json!(saved.values())]);
}

#[tokio::test]
async fn unsupported_and_protected_fields_cannot_be_read_set_or_cleared() {
    let world = World::new();
    world.fakes.script("echo", echo);
    let manifest = r#"
provides = ["echo/v1"]
settings = [
  { key = "screen", kind = "text", default = "main", title = { zh = "屏幕", en = "Screen" } },
  { key = "protected", kind = "password", secret_id = "example", title = { zh = "凭据", en = "Credential" } },
  { key = "marked", kind = "text", secret_id = "example2", title = { zh = "标记", en = "Marked" } },
  { key = "future", kind = "future", title = { zh = "未知", en = "Unknown" } },
  { key = "broken", kind = "text", max_length = "bad", title = { zh = "错误", en = "Bad" } }
]
"#;
    world.install(ID, "echo", manifest).await;
    world.up(ID).await;
    let k = &world.kernel;
    let original = k.settings_snapshot(ID).await.unwrap();
    assert_eq!(json!(original.values()), json!({"screen":"main"}));
    assert!(!format!("{original:?}").contains("main"));
    for (key, reason) in [
        ("other", SettingIssue::Undeclared),
        ("protected", SettingIssue::Protected),
        ("marked", SettingIssue::Protected),
        ("future", SettingIssue::InvalidDeclaration),
        ("broken", SettingIssue::InvalidDeclaration),
    ] {
        let invalid = SettingsError::Invalid {
            key: key.into(),
            reason,
        };
        let set = save(&world, &original, json!({(key):"test"})).await;
        assert_eq!(set.unwrap_err(), invalid);
        let clear = k.patch_settings(ID, &original, BTreeMap::new(), [key.into()].into());
        assert_eq!(clear.await.unwrap_err(), invalid);
    }
    assert!(!world.inside(FILE).exists());
    save(&world, &original, json!({"screen":"right"}))
        .await
        .unwrap();
    assert_eq!(notifications(&world).await, [json!({"screen":"right"})]);
}

#[tokio::test]
async fn same_version_replacement_rollback_and_reinstall_all_require_a_new_snapshot() {
    let world = running("rust").await;
    let k = &world.kernel;
    let first = k.settings_snapshot(ID).await.unwrap();
    assert!(first.matches_manifest(k.plugins()[0].manifest.as_ref().unwrap()));
    let edits = json!({"screen":"right"});
    let other = "@two/screens";
    world.install(other, "echo", FIELDS).await;
    world.up(other).await;
    let wrong = k.patch_settings(other, &first, values(edits.clone()), Default::default());
    assert_eq!(wrong.await.unwrap_err(), SettingsError::Conflict);
    let folder = world.package(ID, "1.0.0", "echo", &FIELDS.replace("max = 4", "max = 3"));
    k.install(folder, false, Patience::User).await.unwrap();
    assert_eq!(
        save(&world, &first, edits.clone()).await.unwrap_err(),
        SettingsError::Conflict
    );
    let next = k.settings_snapshot(ID).await.unwrap();
    let old = k.snapshots(ID).remove(0);
    k.go_back_to(ID, &old.name).await.unwrap();
    for stale in [&first, &next] {
        assert_eq!(
            save(&world, stale, edits.clone()).await.unwrap_err(),
            SettingsError::Conflict
        );
    }
    let current = k.settings_snapshot(ID).await.unwrap();
    k.uninstall(ID, false).await.unwrap();
    assert_eq!(
        k.settings_snapshot(ID).await.unwrap_err(),
        SettingsError::NotInstalled
    );
    assert_eq!(
        save(&world, &current, edits.clone()).await.unwrap_err(),
        SettingsError::NotInstalled
    );
    assert!(!world.inside(FILE).exists());
    world.install(ID, "echo", FIELDS).await;
    assert_eq!(
        save(&world, &current, edits).await.unwrap_err(),
        SettingsError::Conflict
    );
}

#[tokio::test]
async fn an_update_blocks_only_its_own_settings_and_a_backup_blocks_writes() {
    let world = World::new();
    let k = &world.kernel;
    world.fakes.script("echo", echo);
    let (finish, ready) = oneshot::channel();
    let (waiting, waits) = oneshot::channel();
    *lock(&world.fakes.leaving) = Some(Box::pin(async move {
        waiting.send(()).unwrap();
        ready.await.unwrap();
    }));
    world.install(ID, "echo", FIELDS).await;
    world.up(ID).await;
    let other = "@two/screens";
    world.install(other, "echo", FIELDS).await;
    world.up(other).await;
    let a = k.settings_snapshot(ID).await.unwrap();
    let b = k.settings_snapshot(other).await.unwrap();
    let edits = json!({"size":3});
    let backup = k.prepare_backup().await.unwrap().unwrap();
    assert_eq!(
        save(&world, &a, edits.clone()).await.unwrap_err(),
        SettingsError::Busy
    );
    drop(backup);

    let folder = world.package(ID, "2.0.0", "echo", FIELDS);
    let updating = Arc::clone(k);
    let update = tokio::spawn(async move { updating.install(folder, false, Patience::User).await });
    let limit = Duration::from_secs(5);
    timeout(limit, waits).await.unwrap().unwrap();
    assert_eq!(
        k.settings_snapshot(ID).await.unwrap_err(),
        SettingsError::Busy
    );
    let patch = save(&world, &a, edits.clone());
    assert_eq!(
        timeout(limit, patch).await.unwrap().unwrap_err(),
        SettingsError::Busy
    );
    let independent = k.patch_settings(other, &b, values(edits), Default::default());
    timeout(limit, independent).await.unwrap().unwrap();
    finish.send(()).unwrap();
    update.await.unwrap().unwrap();
    assert!(!world.inside(FILE).exists());
}

#[tokio::test]
async fn saving_while_disabled_does_not_launch_and_the_next_start_uses_the_whole_batch() {
    let world = running("node").await;
    let k = &world.kernel;
    k.turn_off(ID, Why::User).await.unwrap();
    let before = k.settings_snapshot(ID).await.unwrap();
    let edits = json!({"screen":"external", "layout":"wide"});
    let saved = save(&world, &before, edits.clone()).await.unwrap();
    assert_eq!(stored(&world), edits);
    assert_eq!(
        k.status(ID),
        Some(Status::Off {
            why: Some(Why::User)
        })
    );
    assert_eq!(world.fakes.launches.load(Ordering::SeqCst), 1);
    k.turn_on(ID).await.unwrap();
    world.up(ID).await;
    assert!(notifications(&world).await.is_empty());
    let expected = json!(saved.values());
    assert!(lock(&world.fakes.heard).iter().any(|(_, text)| {
        let message: Value = serde_json::from_str(text).unwrap();
        message.pointer("/start/settings") == Some(&expected)
    }));
}

#[tokio::test]
async fn a_needed_setting_wakes_a_dormant_plugin_after_the_commit() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world
        .install(
            ID,
            "echo",
            &format!("start_if = \"setting:screen\"\n{FIELDS}"),
        )
        .await;
    assert_eq!(world.kernel.status(ID), Some(Status::NotNeeded));
    let before = world.kernel.settings_snapshot(ID).await.unwrap();
    let edits = json!({"screen":"right", "layout":"wide"});
    save(&world, &before, edits.clone()).await.unwrap();
    world.up(ID).await;
    assert_eq!(stored(&world), edits);
    assert_eq!(world.fakes.launches.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_damaged_or_unreadable_file_is_never_replaced_with_a_backup_or_defaults() {
    let world = running("rust").await;
    let before = world.kernel.settings_snapshot(ID).await.unwrap();
    let good = save(&world, &before, json!({"size":2})).await.unwrap();
    let path = world.inside(FILE);
    fs::write(&path, "{").unwrap();
    let k = &world.kernel;
    assert_eq!(
        k.settings_snapshot(ID).await.unwrap_err(),
        SettingsError::ReadFailed
    );
    assert_eq!(
        save(&world, &good, json!({"take":true})).await.unwrap_err(),
        SettingsError::ReadFailed
    );
    assert_eq!(fs::read(&path).unwrap(), b"{");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(
        k.settings_snapshot(ID).await.unwrap_err(),
        SettingsError::ReadFailed
    );
    assert_eq!(
        save(&world, &good, json!({"take":true})).await.unwrap_err(),
        SettingsError::ReadFailed
    );
    assert!(path.is_dir());
    assert_eq!(shortcuts(&world), 0);
    assert_eq!(notifications(&world).await, [json!(good.values())]);
}

#[cfg(windows)]
#[tokio::test]
async fn a_readable_file_held_against_replacement_can_be_retried_without_a_false_success() {
    use std::os::windows::fs::OpenOptionsExt;

    for runtime in ["rust", "node"] {
        let world = running(runtime).await;
        let path = world.inside(FILE);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let raw = json!({"size":1, "rules":[{"id":"a","name":"One","width":1,"legacy":null}]});
        fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        let before = world.kernel.settings_snapshot(ID).await.unwrap();
        let mut edits = json!({"take":true, "size":3, "rules":[{"id":"a","name":"One","width":2}]});
        assert_eq!(
            save(&world, &before, edits.clone()).await.unwrap_err(),
            SettingsError::SaveFailed
        );
        assert_eq!(stored(&world), raw);
        assert_eq!(shortcuts(&world), 0);
        assert!(notifications(&world).await.is_empty());
        drop(held);
        let after = save(&world, &before, edits.clone()).await.unwrap();
        edits["rules"][0]["legacy"] = Value::Null;
        assert_eq!(stored(&world), edits);
        assert_eq!(after.values()["rules"], edits["rules"]);
        assert_eq!(notifications(&world).await, [json!(after.values())]);
        assert_eq!(shortcuts(&world), 1);
    }
}

#[tokio::test]
async fn same_timestamp_and_same_display_cannot_hide_a_change_to_an_existing_file() {
    let world = running("rust").await;
    let path = world.inside(FILE);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, br#"{"size":2}"#).unwrap();
    let time = path.metadata().unwrap().modified().unwrap();
    let before = world.kernel.settings_snapshot(ID).await.unwrap();
    let changed = br#"{"size":2,"screen":"main"}"#;
    fs::write(&path, changed).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(time)
        .unwrap();
    let after = world.kernel.settings_snapshot(ID).await.unwrap();
    assert_eq!(before.values(), after.values());
    assert!(after.is_set("screen"));
    assert_eq!(
        save(&world, &before, json!({"take":true}))
            .await
            .unwrap_err(),
        SettingsError::Conflict
    );
    assert_eq!(fs::read(&path).unwrap(), changed);
    assert!(notifications(&world).await.is_empty());
    assert_eq!(shortcuts(&world), 0);
}

#[tokio::test]
async fn direct_set_and_adopt_enforce_validation_and_respect_backup_and_update_locks() {
    let world = World::new();
    world.fakes.script("echo", echo);
    let (finish, ready) = oneshot::channel();
    let (waiting, waits) = oneshot::channel();
    *lock(&world.fakes.leaving) = Some(Box::pin(async move {
        waiting.send(()).unwrap();
        ready.await.unwrap();
    }));
    let manifest = r#"
provides = ["echo/v1"]
commands = [
  { id = "open", title = { zh = "开", en = "Open" }, win_v_setting = "take" }
]
settings = [
  { key = "screen", kind = "text", default = "main", title = { zh = "屏", en = "S" } },
  { key = "size", kind = "number", min = 1, max = 4, title = { zh = "大", en = "Z" } },
  { key = "take", kind = "toggle", default = false, title = { zh = "接", en = "T" } },
  { key = "secret", kind = "password", secret_id = "s1", title = { zh = "密", en = "P" } },
  { key = "marked", kind = "text", secret_id = "s2", title = { zh = "标", en = "M" } }
]
"#;
    world.install(ID, "echo", manifest).await;
    world.up(ID).await;
    let k = &world.kernel;

    for (key, bad) in [
        ("secret", json!("pw")),
        ("marked", json!("pw")),
        ("size", json!(9)),
        ("size", json!("2")),
        ("screen", json!(false)),
    ] {
        assert!(k.set(ID, key, Some(bad.clone())).is_err(), "{key}");
        assert!(!k.adopt(ID, key, bad).unwrap(), "{key}");
    }
    assert!(k.set(ID, "secret", None).is_err());
    assert!(k.set(ID, "marked", None).is_err());
    assert!(!world.inside(FILE).exists());

    assert!(k.adopt(ID, "size", json!(3)).unwrap());
    assert_eq!(stored(&world), json!({"size": 3}));

    let backup = k.prepare_backup().await.unwrap().unwrap();
    assert!(k.set(ID, "size", Some(json!(2))).is_err());
    assert!(k.adopt(ID, "screen", json!("left")).is_err());
    assert!(k.set_key(ID, "open", Some("Ctrl+K")).is_err());
    assert!(k.choose("echo/v1", ID).is_err());
    assert!(k.choose_deputy(Some(ID)).is_err());
    drop(backup);

    let folder = world.package(ID, "2.0.0", "echo", manifest);
    let updating = Arc::clone(k);
    let update = tokio::spawn(async move { updating.install(folder, false, Patience::User).await });
    timeout(Duration::from_secs(5), waits).await.unwrap().unwrap();
    assert!(k.set(ID, "size", Some(json!(2))).is_err());
    assert!(k.adopt(ID, "screen", json!("left")).is_err());
    finish.send(()).unwrap();
    update.await.unwrap().unwrap();
    assert_eq!(stored(&world), json!({"size": 3}));
    k.close().await;
}

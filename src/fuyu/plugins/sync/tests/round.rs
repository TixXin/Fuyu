mod world;

use std::sync::Arc;

use fuyu_contracts_sync::data::{Entry, NOTES, SNIPPETS, SyncDataV1, TODOS, UNKNOWN_AT};
use fuyu_plugin::Surface;
use fuyu_plugin::api::{Contract, Inbound, raw};
use fuyu_plugin::fake::Fake;
use sync::feed::{GATHER_TIMER, Got, to_write};
use sync::planner::keep;
use fuyu_plugin::api::Point;
use fuyu_system_base::timer::Due;
use fuyu_system_data::fs::{At, Fs};
use serde_json::{Value, json};
use sync::{
    SETTINGS_PAGE, STARTUP_TIMER,
    categories::SyncCategory,
    config::{
        CategoryState, ConfirmReason, ENCRYPTION_DATA_KEY_SECRET, SyncBackendKind, SyncConfig,
        SyncPhase,
    },
    crypto::{DataKey, KdfStrength},
    e2ee::{
        E2eeDeps, change_passphrase, disable_encryption, enable_encryption, unlock_encryption,
    },
    layout::{META_FILE, is_sealed},
    store::{EncryptedRecords, folder_key, same_target, webdav_key},
    transport::RateBudget,
};
use world::{FIXED_NOW_MS, TEST_PLUGIN, TestWorld, call};

fn fire_timer(fake: &mut fuyu_plugin::fake::Fake<sync::Sync>, id: &str) {
    let now = fake.now() as i64;
    fake.emit(
        fuyu_system_base::timer::TimerV1::due(),
        &Due {
            id: id.into(),
            seq: 1,
            due_ms: now,
            fired_ms: now,
            missed: false,
        },
    );
}

fn setup_cloud_dir(world: &TestWorld, dir: &str) {
    let _ = futures_poll(
        world.raw_fs.create_dir(
            fuyu_plugin::api::Caller::default(),
            At {
                path: dir.to_owned(),
            },
        ),
    );
}

fn futures_poll<F: std::future::Future>(fut: F) -> F::Output {
    let mut pinned = std::pin::pin!(fut);
    let waker = std::task::Waker::noop();
    let mut cx = std::task::Context::from_waker(waker);
    match pinned.as_mut().poll(&mut cx) {
        std::task::Poll::Ready(val) => val,
        std::task::Poll::Pending => panic!("expected immediate future in FakeFs"),
    }
}

fn copy_cloud_tree(src: &TestWorld, dst: &TestWorld, root: &str) {
    setup_cloud_dir(dst, root);
    copy_dir_rec(src, dst, root);
}

fn copy_dir_rec(src: &TestWorld, dst: &TestWorld, dir: &str) {
    let Ok(listing) = futures_poll(
        src.raw_fs.list(
            fuyu_plugin::api::Caller::default(),
            At {
                path: dir.to_owned(),
            },
        ),
    ) else {
        return;
    };
    for entry in listing.entries {
        let child = format!("{dir}/{}", entry.name);
        if entry.kind == fuyu_system_data::fs::Kind::Dir {
            setup_cloud_dir(dst, &child);
            copy_dir_rec(src, dst, &child);
        } else if let Some(bytes) = src.raw_fs.file(&child) {
            dst.raw_fs.put(&child, bytes);
        }
    }
}

fn configure_folder(world: &TestWorld, folder: &str) {
    let cfg = SyncConfig {
        version: 1,
        backend: Some(SyncBackendKind::Folder),
        folder: Some(folder.into()),
        ..SyncConfig::default()
    };
    world.put_own_file("sync-config.json", serde_json::to_vec(&cfg).unwrap());
}

fn fast_kdf() -> KdfStrength {
    KdfStrength {
        memory_kib: 8_192,
        iterations: 1,
        parallelism: 1,
    }
}

fn world_e2ee_deps(world: &TestWorld) -> E2eeDeps {
    world.e2ee_deps()
}

#[test]
fn two_devices_folder_sync_live_todos_daily_notes_and_conflict_files() {
    let cloud = "/cloud/FuyuSync";
    let world_a = TestWorld::default();
    setup_cloud_dir(&world_a, cloud);
    configure_folder(&world_a, cloud);
    world_a.put_own_file(
        "sync-device.json",
        br#"{"deviceId":"deva000000000001","createdAt":1800000000000}"#.to_vec(),
    );
    world_a.todos.put_local("todo-1", "Buy coffee beans", false);
    world_a.notes.put("2027-01-15", "Shared agenda\nItem from A");

    let mut fake_a = world_a.boot("en");
    world_a.round(&mut fake_a, |fake| fire_timer(fake, STARTUP_TIMER));
    assert_eq!(fake_a.plugin().status.phase, SyncPhase::Idle);

    let world_b = TestWorld::default();
    copy_cloud_tree(&world_a, &world_b, cloud);
    configure_folder(&world_b, cloud);
    world_b.put_own_file(
        "sync-device.json",
        br#"{"deviceId":"devb000000000002","createdAt":1800000000000}"#.to_vec(),
    );

    world_b.raw_fs.put(
        &format!("{cloud}/fuyu-sync/devices/deva000000000001/todos (2).json"),
        b"corrupt conflict copy".to_vec(),
    );
    world_b.raw_fs.put(
        &format!("{cloud}/fuyu-sync/devices/deva000000000001/todos.sync-conflict.json"),
        b"corrupt conflict copy".to_vec(),
    );
    world_b.raw_fs.put(
        &format!("{cloud}/fuyu-sync/devices/deva000000000001/~$todos.json"),
        b"temp lock".to_vec(),
    );

    let real_todos = world_b
        .raw_fs
        .file(&format!("{cloud}/fuyu-sync/devices/deva000000000001/todos.json"))
        .unwrap();
    let _ = futures_poll(world_b.raw_fs.remove(
        fuyu_plugin::api::Caller::default(),
        fuyu_system_data::fs::Remove {
            path: format!("{cloud}/fuyu-sync/devices/deva000000000001/todos.json"),
            recursive: false,
            permanent: true,
        },
    ));
    world_b.raw_fs.put(
        &format!("{cloud}/fuyu-sync/devices/deva000000000001/.todos.json.icloud"),
        b"icloud placeholder".to_vec(),
    );

    let mut fake_b = world_b.boot("en");
    world_b.round(&mut fake_b, |fake| fire_timer(fake, STARTUP_TIMER));
    assert_eq!(fake_b.plugin().status.skipped_files, 1);
    assert!(world_b.todos.all().is_empty());

    world_b.raw_fs.put(
        &format!("{cloud}/fuyu-sync/devices/deva000000000001/todos.json"),
        real_todos,
    );
    fake_b.pass(10_000);
    world_b.round(&mut fake_b, |fake| {
        fake.command("sync-now");
    });
    assert_eq!(fake_b.plugin().status.phase, SyncPhase::Idle);
    assert_eq!(world_b.todos.all().len(), 1);
    assert_eq!(world_b.todos.all()[0].title, "Buy coffee beans");
    assert_eq!(fake_b.plugin().status.devices.len(), 2);

    world_b.notes.put("2027-01-15", "Shared agenda\nNote edited on B");
    fake_b.pass(5_000);
    world_b.round(&mut fake_b, |fake| {
        fake.command("sync-now");
    });

    copy_cloud_tree(&world_b, &world_a, cloud);
    world_a.notes.put("2027-01-15", "Shared agenda\nNote edited on A");
    fake_a.pass(20_000);
    world_a.round(&mut fake_a, |fake| {
        fake.command("sync-now");
    });

    let merged_note = futures_poll(fuyu_contracts_planner::notes::Notes::get(
        &*world_a.notes,
        fuyu_plugin::api::Caller::default(),
        fuyu_contracts_planner::notes::Ask { date: None },
    ))
    .unwrap();
    assert!(merged_note.note.contains("Note edited on A"));
    assert!(merged_note.note.contains("Note edited on B"));
    assert!(merged_note.note.contains("——— devb000000000002 ———"));
}

#[test]
fn deletion_brake_remote_cleared_seen_writes_and_schema_versions() {
    let cloud = "/cloud/BrakeSync";
    let world_a = TestWorld::default();
    setup_cloud_dir(&world_a, cloud);
    configure_folder(&world_a, cloud);
    world_a.put_own_file(
        "sync-device.json",
        br#"{"deviceId":"deva000000000001","createdAt":1800000000000}"#.to_vec(),
    );

    let mut items = Vec::new();
    for i in 0..10 {
        items.push(json!({
            "id": format!("bm-{i}"),
            "url": format!("https://example.com/{i}"),
            "title": format!("Link {i}"),
            "sortKey": format!("A{i}")
        }));
    }
    world_a.put_own_file(
        "sync-local/links.json",
        serde_json::to_vec(&json!({ "items": items, "tombstones": [] })).unwrap(),
    );

    let mut fake_a = world_a.boot("en");
    fire_timer(&mut fake_a, STARTUP_TIMER);
    assert_eq!(fake_a.plugin().status.phase, SyncPhase::Idle);

    let mut peer_tombstones = serde_json::Map::new();
    let mut peer_entries = serde_json::Map::new();
    for i in 0..6 {
        peer_tombstones.insert(
            format!("bm-{i}"),
            json!("001800000050000-000000-devb000000000002"),
        );
    }
    for i in 6..10 {
        peer_entries.insert(
            format!("bm-{i}"),
            json!({
                "value": {
                    "id": format!("bm-{i}"),
                    "url": format!("https://example.com/{i}"),
                    "title": format!("Link {i}"),
                    "sortKey": format!("A{i}")
                },
                "updatedAt": "001800000010000-000000-devb000000000002"
            }),
        );
    }
    world_a.raw_fs.put(
        &format!("{cloud}/fuyu-sync/devices/devb000000000002/links.json"),
        serde_json::to_vec(&json!({
            "schemaVersion": 1,
            "category": "links",
            "deviceId": "devb000000000002",
            "writtenAt": FIXED_NOW_MS + 50_000,
            "entries": peer_entries,
            "tombstones": peer_tombstones
        }))
        .unwrap(),
    );

    fake_a.pass(60_000);
    fake_a.command("sync-now");
    assert_eq!(fake_a.plugin().status.phase, SyncPhase::NeedsConfirm);
    let confirm = fake_a.plugin().status.confirm.as_ref().unwrap();
    assert_eq!(confirm.reason, ConfirmReason::ManyDeletions);
    assert_eq!(confirm.removed, 6);
    assert_eq!(confirm.total, 10);

    let settings = Surface::new(Point::Settings, SETTINGS_PAGE);
    fake_a.click(&settings, "Confirm & continue");
    assert_eq!(fake_a.plugin().status.phase, SyncPhase::Idle);
    let after_links: Value =
        serde_json::from_slice(&world_a.own_file("sync-local/links.json").unwrap()).unwrap();
    assert_eq!(after_links["items"].as_array().unwrap().len(), 4);

    world_a.raw_fs.put(
        &format!("{cloud}/fuyu-sync/devices/devb000000000002/links.json"),
        serde_json::to_vec(&json!({
            "schemaVersion": 1,
            "category": "links",
            "deviceId": "devb000000000002",
            "writtenAt": FIXED_NOW_MS + 10_000,
            "entries": {},
            "tombstones": {}
        }))
        .unwrap(),
    );
    fake_a.pass(5_000);
    fake_a.command("sync-now");
    assert_eq!(fake_a.plugin().status.skipped_files, 1);

    world_a.raw_fs.put(
        &format!("{cloud}/fuyu-sync/devices/devb000000000002/links.json"),
        serde_json::to_vec(&json!({
            "schemaVersion": 2,
            "category": "links",
            "deviceId": "devb000000000002",
            "writtenAt": FIXED_NOW_MS + 90_000,
            "entries": {}
        }))
        .unwrap(),
    );
    fake_a.pass(5_000);
    world_a.round(&mut fake_a, |fake| {
        fake.command("sync-now");
    });
    assert_eq!(fake_a.plugin().status.phase, SyncPhase::NewerVersion);
    let links_st = fake_a
        .plugin()
        .status
        .categories
        .iter()
        .find(|c| c.category == SyncCategory::Links)
        .unwrap();
    assert_eq!(links_st.state, CategoryState::NewerVersion);
    let todos_st = fake_a
        .plugin()
        .status
        .categories
        .iter()
        .find(|c| c.category == SyncCategory::Todos)
        .unwrap();
    assert_eq!(todos_st.state, CategoryState::Ok);

    world_a.raw_fs.put(
        &format!("{cloud}/{META_FILE}"),
        serde_json::to_vec(&json!({ "schemaVersion": 2, "app": "fuyu" })).unwrap(),
    );
    world_a.round(&mut fake_a, |fake| {
        fake.command("sync-now");
    });
    assert_eq!(fake_a.plugin().status.phase, SyncPhase::NewerVersion);

    let _ = futures_poll(world_a.raw_fs.remove(
        fuyu_plugin::api::Caller::default(),
        fuyu_system_data::fs::Remove {
            path: format!("{cloud}/{META_FILE}"),
            recursive: false,
            permanent: true,
        },
    ));
    world_a.round(&mut fake_a, |fake| {
        fake.command("sync-now");
    });
    assert_eq!(fake_a.plugin().status.phase, SyncPhase::NeedsConfirm);
    assert_eq!(
        fake_a.plugin().status.confirm.as_ref().unwrap().reason,
        ConfirmReason::RemoteCleared
    );
}

#[test]
fn e2ee_lifecycle_downgrade_guards_plain_agreed_and_multi_location_key_retention() {
    assert!(same_target(
        &folder_key(r"C:\Users\Alice\Sync\..\Sync\"),
        &folder_key("c:/users/alice/sync")
    ));
    assert!(same_target(
        &webdav_key("https://dav.example.com:443/dav/%7Esync", "alice"),
        &webdav_key("https://DAV.EXAMPLE.COM/dav/~sync/", "alice")
    ));

    let cloud = "/cloud/EncSync";
    let world_a = TestWorld::default();
    setup_cloud_dir(&world_a, cloud);
    configure_folder(&world_a, cloud);
    world_a.put_own_file(
        "sync-device.json",
        br#"{"deviceId":"deva000000000001","createdAt":1800000000000}"#.to_vec(),
    );
    world_a.todos.put_local("enc-1", "Secret roadmap", false);

    let mut fake_a = world_a.boot("en");
    world_a.round(&mut fake_a, |fake| fire_timer(fake, STARTUP_TIMER));

    futures_poll(enable_encryption(
        world_e2ee_deps(&world_a),
        "ten-char-passphrase".into(),
        fast_kdf(),
        FIXED_NOW_MS + 1_000,
        RateBudget::new(),
    ))
    .unwrap();

    let sealed_todos = world_a
        .raw_fs
        .file(&format!("{cloud}/fuyu-sync/devices/deva000000000001/todos.json"))
        .unwrap();
    assert!(is_sealed(&sealed_todos));

    let world_b = TestWorld::default();
    copy_cloud_tree(&world_a, &world_b, cloud);
    configure_folder(&world_b, cloud);
    world_b.put_own_file(
        "sync-device.json",
        br#"{"deviceId":"devb000000000002","createdAt":1800000000000}"#.to_vec(),
    );
    let mut fake_b = world_b.boot("en");
    world_b.round(&mut fake_b, |fake| fire_timer(fake, STARTUP_TIMER));
    assert_eq!(fake_b.plugin().status.phase, SyncPhase::Locked);

    let key_hex = futures_poll(fuyu_system_machine::secrets::Secrets::get(
        &*world_a.secrets,
        fuyu_plugin::api::Caller::of(&Arc::from(TEST_PLUGIN)),
        fuyu_system_machine::secrets::Get {
            name: ENCRYPTION_DATA_KEY_SECRET.into(),
            plugin: None,
        },
    ))
    .unwrap()
    .value;
    let data_key = DataKey::from_hex(&key_hex).unwrap();
    let recovery_key = data_key.to_recovery_key();

    let caller_b = fuyu_plugin::api::Caller::of(&Arc::from(TEST_PLUGIN));
    futures_poll(fuyu_system_machine::secrets::Secrets::set(
        &*world_b.secrets,
        caller_b,
        fuyu_system_machine::secrets::Set {
            name: ENCRYPTION_DATA_KEY_SECRET.into(),
            value: DataKey::from_recovery_key(&recovery_key).unwrap().to_hex(),
        },
    ))
    .unwrap();
    world_b.round(&mut fake_b, |fake| {
        fake.command("sync-now");
    });
    assert_eq!(fake_b.plugin().status.phase, SyncPhase::Idle);
    assert_eq!(world_b.todos.all()[0].title, "Secret roadmap");

    let _ = unlock_encryption;
    futures_poll(change_passphrase(
        world_e2ee_deps(&world_a),
        "ten-char-passphrase".into(),
        "brand-new-passphrase".into(),
        fast_kdf(),
        FIXED_NOW_MS + 2_000,
        RateBudget::new(),
    ))
    .unwrap();
    copy_cloud_tree(&world_a, &world_b, cloud);
    fake_b.pass(5_000);
    world_b.round(&mut fake_b, |fake| {
        fake.command("sync-now");
    });
    assert_eq!(fake_b.plugin().status.phase, SyncPhase::Idle);

    world_a.put_own_file(
        "sync-encrypted.json",
        serde_json::to_vec(&json!({
            format!("folder:{cloud}"): data_key.key_id(),
            "folder:/cloud/SecondEncrypted": data_key.key_id()
        }))
        .unwrap(),
    );

    let _ = futures_poll(world_a.raw_fs.remove(
        fuyu_plugin::api::Caller::default(),
        fuyu_system_data::fs::Remove {
            path: format!("{cloud}/{META_FILE}"),
            recursive: false,
            permanent: true,
        },
    ));
    fake_a.pass(5_000);
    world_a.round(&mut fake_a, |fake| {
        fake.command("sync-now");
    });
    assert_eq!(fake_a.plugin().status.phase, SyncPhase::NeedsConfirm);
    assert_eq!(
        fake_a.plugin().status.confirm.as_ref().unwrap().reason,
        ConfirmReason::EncryptionRemoved
    );

    let settings = Surface::new(Point::Settings, SETTINGS_PAGE);
    world_a.round(&mut fake_a, |fake| {
        fake.click(&settings, "Continue unencrypted");
    });
    assert_eq!(fake_a.plugin().status.phase, SyncPhase::Idle);

    let kept_secret = futures_poll(fuyu_system_machine::secrets::Secrets::get(
        &*world_a.secrets,
        fuyu_plugin::api::Caller::of(&Arc::from(TEST_PLUGIN)),
        fuyu_system_machine::secrets::Get {
            name: ENCRYPTION_DATA_KEY_SECRET.into(),
            plugin: None,
        },
    ));
    assert!(kept_secret.is_ok());

    fake_a.pass(5_000);
    world_a.round(&mut fake_a, |fake| {
        fake.command("sync-now");
    });
    assert_eq!(fake_a.plugin().status.phase, SyncPhase::Idle);

    let new_sealed = sync::crypto::seal_bytes(
        &data_key,
        "fuyu-sync/devices/devb000000000002/links.json",
        1,
        br#"{"schemaVersion":1}"#,
    )
    .unwrap();
    world_a.raw_fs.put(
        &format!("{cloud}/fuyu-sync/devices/devb000000000002/links.json"),
        new_sealed,
    );
    fake_a.pass(5_000);
    world_a.round(&mut fake_a, |fake| {
        fake.command("sync-now");
    });
    assert_eq!(fake_a.plugin().status.phase, SyncPhase::NeedsConfirm);
    assert_eq!(
        fake_a.plugin().status.confirm.as_ref().unwrap().reason,
        ConfirmReason::EncryptionRemoved
    );

    world_a.put_own_file(
        "sync-encrypted.json",
        b"{\n  \"folder:/salvaged/one\": \"abcdef012345\",\n  CORRUPTED_LINE!!!\n".to_vec(),
    );
    let salvaged = futures_poll(EncryptedRecords::open(
        &*world_a.slim_fs(),
        FIXED_NOW_MS + 99_000,
    ))
    .unwrap();
    assert_eq!(
        salvaged.find("folder:/salvaged/one").as_deref(),
        Some("abcdef012345")
    );
    assert!(world_a
        .own_file(&format!(
            "sync-encrypted.damaged-{}.json",
            FIXED_NOW_MS + 99_000
        ))
        .is_some());

    let cloud_c = "/cloud/DisableEnc";
    let world_c = TestWorld::default();
    setup_cloud_dir(&world_c, cloud_c);
    configure_folder(&world_c, cloud_c);
    world_c.put_own_file(
        "sync-device.json",
        br#"{"deviceId":"devc000000000003","createdAt":1800000000000}"#.to_vec(),
    );
    world_c.todos.put_local("c-1", "Plain after disable", false);
    let mut fake_c = world_c.boot("en");
    world_c.round(&mut fake_c, |fake| fire_timer(fake, STARTUP_TIMER));
    world_c
        .secrets
        .put(TEST_PLUGIN, ENCRYPTION_DATA_KEY_SECRET, &data_key.to_hex());
    futures_poll(enable_encryption(
        world_e2ee_deps(&world_c),
        "disable-me-passphrase".into(),
        fast_kdf(),
        FIXED_NOW_MS + 3_000,
        RateBudget::new(),
    ))
    .unwrap();
    world_c.raw_fs.put(
        &format!("{cloud_c}/fuyu-sync/devices/devc000000000003/v4-plugin-secrets.json"),
        b"{\"fuyuEncrypted\":1}".to_vec(),
    );
    futures_poll(disable_encryption(
        world_e2ee_deps(&world_c),
        "disable-me-passphrase".into(),
        FIXED_NOW_MS + 4_000,
        RateBudget::new(),
    ))
    .unwrap();
    let unsealed = world_c
        .raw_fs
        .file(&format!("{cloud_c}/fuyu-sync/devices/devc000000000003/todos.json"))
        .unwrap();
    assert!(!is_sealed(&unsealed));
    assert!(world_c
        .raw_fs
        .file(&format!(
            "{cloud_c}/fuyu-sync/devices/devc000000000003/v4-plugin-secrets.json"
        ))
        .is_none());
}

fn say(fake: &mut Fake<sync::Sync>, id: u64, method: &str, body: Value) {
    fake.send(Inbound::Call {
        id,
        service: SyncDataV1::NAME.to_owned(),
        method: method.to_owned(),
        body: raw(&body).unwrap(),
        caller: vec!["@fuyu/snippets".to_owned()],
    });
}

fn device(cloud: &str, world: &TestWorld, id: &str) {
    configure_folder(world, cloud);
    world.put_own_file(
        "sync-device.json",
        format!(r#"{{"deviceId":"{id}","createdAt":1800000000000}}"#).into_bytes(),
    );
}

#[test]
fn what_a_data_plugin_gives_reaches_the_other_computer_and_comes_back_as_a_write() {
    let cloud = "/cloud/FuyuSync";
    let world_a = TestWorld::default();
    setup_cloud_dir(&world_a, cloud);
    device(cloud, &world_a, "deva000000000001");
    let phrase = json!({ "id": "p1", "title": "Hello", "text": "hello there" });

    let mut fake_a = world_a.boot("en");
    say(&mut fake_a, 1, "offer", json!({ "store": SNIPPETS }));
    fire_timer(&mut fake_a, STARTUP_TIMER);
    let page = json!({
        "ask": 1,
        "store": SNIPPETS,
        "entries": [{ "id": "p1", "atMs": FIXED_NOW_MS, "deleted": false, "value": phrase }],
    });
    say(&mut fake_a, 2, "give", page);
    let written = world_a
        .raw_fs
        .file(&format!("{cloud}/fuyu-sync/devices/deva000000000001/snippets.json"))
        .expect("the phrase is in the shared folder");
    assert!(String::from_utf8(written).unwrap().contains("hello there"));

    let world_b = TestWorld::with_shared_fs(Arc::clone(&world_a.raw_fs));
    device(cloud, &world_b, "devb000000000002");
    let mut fake_b = world_b.boot("en");
    say(&mut fake_b, 1, "offer", json!({ "store": SNIPPETS }));
    fire_timer(&mut fake_b, STARTUP_TIMER);
    say(&mut fake_b, 2, "give", json!({ "ask": 1, "store": SNIPPETS, "entries": [] }));

    let empty = Got::from([(SNIPPETS.to_owned(), Vec::new())]);
    let writes = futures_poll(to_write(world_b.slim_fs(), empty));
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].1[0].value["text"], "hello there");
    assert!(!writes[0].1[0].deleted);

    let same = Got::from([(SNIPPETS.to_owned(), writes[0].1.clone())]);
    assert!(futures_poll(to_write(world_b.slim_fs(), same)).is_empty());
}

#[test]
fn a_removed_to_do_is_removed_elsewhere_and_a_new_day_does_not_erase_its_note() {
    let cloud = "/cloud/FuyuSync";
    let world_a = TestWorld::default();
    setup_cloud_dir(&world_a, cloud);
    device(cloud, &world_a, "deva000000000001");
    let mut fake_a = world_a.boot("en");
    call(&mut fake_a, "offer", json!({ "store": TODOS }));
    call(&mut fake_a, "offer", json!({ "store": NOTES }));
    fire_timer(&mut fake_a, STARTUP_TIMER);
    let todo = json!({ "title": "Water", "completed": false, "scheduled": false });
    let page = |ask: u64, store: &str, entry: Value| json!({ "ask": ask, "store": store, "entries": [entry] });
    let there = json!({ "id": "t1", "atMs": 0, "deleted": false, "value": todo });
    call(&mut fake_a, "give", page(1, TODOS, there));
    let yesterday = json!({ "id": "2027-01-14", "atMs": 0, "deleted": false, "value": { "text": "old" } });
    call(&mut fake_a, "give", page(1, NOTES, yesterday));
    let read = |world: &TestWorld, name: &str| {
        let path = format!("{cloud}/fuyu-sync/devices/deva000000000001/{name}");
        serde_json::from_slice::<Value>(&world.raw_fs.file(&path).unwrap()).unwrap()
    };
    assert!(read(&world_a, "todos.json").to_string().contains("Water"));

    fake_a.pass(10_000);
    fake_a.command("sync-now");
    let gone = json!({ "id": "t1", "atMs": 0, "deleted": true, "value": null });
    call(&mut fake_a, "give", page(2, TODOS, gone));
    let today = json!({ "id": "2027-01-15", "atMs": 0, "deleted": false, "value": {} });
    call(&mut fake_a, "give", page(2, NOTES, today));
    let shared = read(&world_a, "todos.json");
    assert!(!shared.to_string().contains("Water"));
    assert!(shared["tombstones"].to_string().contains("t1"));
    assert!(!shared["notes"].to_string().contains("2027-01-15"));
}

#[test]
fn an_unknown_change_time_counts_as_new_only_when_something_differs() {
    let world = TestWorld::default();
    let entry = |title: &str| Entry {
        id: "t1".into(),
        at_ms: UNKNOWN_AT,
        deleted: false,
        value: json!({ "title": title, "completed": false, "scheduled": false }),
    };
    let kept = |title: &str, now_ms: u64| {
        let got = Got::from([(TODOS.to_owned(), vec![entry(title)])]);
        futures_poll(keep(&*world.slim_fs(), &got, "deva000000000001", now_ms)).unwrap();
        let mirror = world.own_file("sync-local/todos.json").unwrap();
        serde_json::from_slice::<Value>(&mirror).unwrap()["todos"][0]["updatedAt"].clone()
    };

    let first = kept("Water", 1_000);
    assert_eq!(kept("Water", 2_000), first);
    assert_ne!(kept("Water the plants", 3_000), first);
    assert_ne!(kept("Water", 500), first);

    let older = Entry {
        id: "2027-01-15".into(),
        at_ms: 1,
        deleted: false,
        value: json!({ "text": "stale" }),
    };
    let newer = Entry { at_ms: 4_000, value: json!({ "text": "fresh" }), ..older.clone() };
    for note in [newer, older] {
        let got = Got::from([(NOTES.to_owned(), vec![note])]);
        futures_poll(keep(&*world.slim_fs(), &got, "deva000000000001", 5_000)).unwrap();
    }
    let mirror = world.own_file("sync-local/todos.json").unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&mirror).unwrap()["dailyNote"], "fresh");
}

#[test]
fn a_round_goes_on_when_a_data_plugin_never_answers() {
    let cloud = "/cloud/FuyuSync";
    let world = TestWorld::default();
    setup_cloud_dir(&world, cloud);
    device(cloud, &world, "deva000000000001");
    let mut fake = world.boot("en");
    call(&mut fake, "offer", json!({ "store": TODOS }));
    fire_timer(&mut fake, STARTUP_TIMER);
    assert!(fake.plugin().screen.busy);

    fire_timer(&mut fake, GATHER_TIMER);
    assert!(!fake.plugin().screen.busy);
    assert_eq!(fake.plugin().status.phase, SyncPhase::Idle);
    assert!(world.own_file("sync-local/todos.json").is_none());
}

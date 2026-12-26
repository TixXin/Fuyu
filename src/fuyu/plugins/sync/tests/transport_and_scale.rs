mod world;

use fuyu_plugin::Surface;
use fuyu_plugin::api::Point;
use fuyu_system_base::timer::Due;
use fuyu_system_data::fs::{At, Fs};
use fuyu_system_net::net::{Chunk, Validators};
use serde_json::{Value, json};
use sync::{
    RETRY_TIMER, SETTINGS_PAGE, STARTUP_TIMER,
    categories::SyncCategory,
    config::{
        CategoryState, ErrorInfo, SyncBackendKind, SyncConfig, SyncPhase, WEBDAV_PASSWORD_SECRET,
    },
    layout::META_FILE,
    services::{FsV1, NetV1, Pace, SecretsV1, TimerV1},
    transport::{
        RateBudget, TransportError, WINDOW_REQUEST_LIMIT, clean_webdav_url, normalize_webdav_url,
    },
    webdav::WebdavTransport,
};
use world::{FIXED_NOW_MS, TestWorld};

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

fn net_reply(status: u16, headers: Vec<(&str, &str)>, body: &str) -> Vec<Chunk> {
    let mut chunks = vec![Chunk::Head {
        status,
        url: String::new(),
        headers: headers
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        not_modified: status == 304,
        validators: Validators::default(),
    }];
    if !body.is_empty() {
        chunks.push(Chunk::Text {
            text: body.to_owned(),
        });
    }
    chunks.push(Chunk::End {
        bytes: body.len() as u64,
    });
    chunks
}

#[test]
fn webdav_transport_propfind_paginate_etags_rate_limit_and_url_guards() {
    assert_eq!(
        normalize_webdav_url("http://dav.example.com/sync"),
        Err(ErrorInfo::WebdavScheme)
    );
    assert_eq!(
        normalize_webdav_url("https://alice:secret@dav.example.com/sync"),
        Err(ErrorInfo::WebdavUrlCreds)
    );
    assert_eq!(
        normalize_webdav_url("https://dav.jianguoyun.com/dav/"),
        Err(ErrorInfo::WebdavNutstoreRoot)
    );
    assert!(normalize_webdav_url("http://192.168.1.50:8080/dav/fuyu").is_ok());
    assert_eq!(
        clean_webdav_url("https://dav.jianguoyun.com/dav/MySync/Fuyu").unwrap(),
        "https://dav.jianguoyun.com/dav/MySync/Fuyu/"
    );

    let world = TestWorld::default();
    let timer_svc = world.slim_timer();
    let mut pace = Pace::new(std::sync::Arc::clone(&timer_svc));
    let mut dav = WebdavTransport::new(
        world.slim_net(),
        world.slim_fs(),
        timer_svc,
        "https://dav.example.com/sync/",
        "alice",
        "super-secret-app-pw",
        FIXED_NOW_MS,
        RateBudget::new(),
    )
    .unwrap();

    let err = futures_poll(dav.check(&mut pace)).unwrap_err();
    if let TransportError::Unavailable(ErrorInfo::WebdavOffline { why }) = err {
        assert!(!why.contains("super-secret-app-pw"));
    } else {
        panic!("expected WebdavOffline");
    }

    world
        .net
        .answer(net_reply(429, vec![("Retry-After", "1")], ""));
    world.net.answer(net_reply(
        207,
        vec![],
        r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:"><d:response><d:href>/sync/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response></d:multistatus>"#,
    ));
    futures_poll(dav.check(&mut pace)).unwrap();
    assert!(world.timer.waits().contains(&1_000));

    world.net.answer(net_reply(
        207,
        vec![("X-NC-Paginate-Total", "3")],
        r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:">
            <d:response><d:href>/sync/fuyu-sync/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
            <d:response><d:href>/sync/fuyu-sync/meta.json</d:href><d:propstat><d:prop><d:resourcetype/><d:getetag>nutstore-unquoted-1</d:getetag></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
        </d:multistatus>"#,
    ));
    world.net.answer(net_reply(
        207,
        vec![],
        r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:">
            <d:response><d:href>/sync/fuyu-sync/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
            <d:response><d:href>/sync/fuyu-sync/devices/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
        </d:multistatus>"#,
    ));
    world.net.answer(net_reply(
        207,
        vec![],
        r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:">
            <d:response><d:href>/sync/fuyu-sync/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
        </d:multistatus>"#,
    ));
    let listed = futures_poll(dav.list("fuyu-sync", &mut pace)).unwrap();
    assert_eq!(listed.len(), 2);

    world.net.answer(net_reply(201, vec![], ""));
    world.net.answer(net_reply(412, vec![], ""));
    world
        .net
        .answer(net_reply(204, vec![("ETag", "\"nutstore-v2\"")], ""));
    futures_poll(dav.write(META_FILE, br#"{"schemaVersion":1}"#, &mut pace)).unwrap();
    let asked = world.net.asked();
    let puts: Vec<_> = asked.iter().filter(|r| r.method == "PUT").collect();
    assert_eq!(puts.len(), 2);
    assert!(
        puts[0]
            .headers
            .iter()
            .any(|(k, v)| k == "If-Match" && v == "nutstore-unquoted-1")
    );
    assert!(
        puts[1]
            .headers
            .iter()
            .any(|(k, v)| k == "If-Match" && v == "\"nutstore-unquoted-1\"")
    );

    let mut budget = RateBudget::new();
    for step in 0..WINDOW_REQUEST_LIMIT {
        assert!(budget.acquire(FIXED_NOW_MS + step as u64).is_ok());
    }
    assert!(budget.acquire(FIXED_NOW_MS + 1_000).is_err());

    let _ = (
        std::any::TypeId::of::<FsV1>(),
        std::any::TypeId::of::<NetV1>(),
        std::any::TypeId::of::<SecretsV1>(),
        std::any::TypeId::of::<TimerV1>(),
        WEBDAV_PASSWORD_SECRET,
    );
}

#[test]
fn unreadable_vs_damaged_files_preserve_config_peers_base_and_device_id() {
    let cloud = "/cloud/FaultSync";
    let world = TestWorld::default();
    setup_cloud_dir(&world, cloud);
    configure_folder(&world, cloud);
    let original_cfg = world.own_file("sync-config.json").unwrap();

    world.fs.set_unreadable("sync-config.json", true);
    let mut fake = world.boot("en");
    assert_eq!(
        fake.plugin().status.error,
        Some(ErrorInfo::ConfigUnreadable)
    );
    assert!(world.timer.set_ids().contains(&RETRY_TIMER.to_owned()));
    world.fs.set_unreadable("sync-config.json", false);
    assert_eq!(world.own_file("sync-config.json").unwrap(), original_cfg);

    world.put_own_file("sync-config.json", b"{not valid json".to_vec());
    fake.command("sync-now");
    assert_eq!(fake.plugin().status.error, Some(ErrorInfo::ConfigDamaged));
    let settings = Surface::new(Point::Settings, SETTINGS_PAGE);
    fake.fill(&settings, "folderPath", cloud);
    assert!(world
        .own_file(&format!("sync-config.json.bad-{}", fake.now()))
        .is_some());

    world.put_own_file(
        "sync-lan-peers.json",
        br#"{"version":1,"peers":[{"fingerprint":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef","deviceId":"peer000000000001","name":"Desk","pairedAt":1}],"clipPush":false}"#.to_vec(),
    );
    world.fs.set_unreadable("sync-lan-peers.json", true);
    fake.command("sync-now");
    assert_eq!(
        fake.plugin().status.error,
        Some(ErrorInfo::LanPeersUnreadable)
    );
    world.fs.set_unreadable("sync-lan-peers.json", false);

    world.put_own_file("sync-device.json", b"broken-device".to_vec());
    fake.pass(1_000);
    fake.command("sync-now");
    assert!(world
        .own_file(&format!("sync-device.damaged-{}.json", fake.now()))
        .is_some());
    let dev_id = fake.plugin().status.device_id.clone().unwrap();
    assert_eq!(dev_id.len(), 16);

    world.fs.set_unreadable("sync-device.json", true);
    fake.command("sync-now");
    assert_eq!(
        fake.plugin().status.error,
        Some(ErrorInfo::DeviceUnreadable)
    );
    world.fs.set_unreadable("sync-device.json", false);

    world.todos.put_local("t-keep", "Keep safe", false);
    world.put_own_file(
        "sync-local/links.json",
        serde_json::to_vec(&json!({
            "items": [{ "id": "l-1", "url": "https://rust-lang.org", "title": "Rust", "sortKey": "M" }],
            "tombstones": []
        }))
        .unwrap(),
    );
    world.round(&mut fake, |fake| {
        fake.command("sync-now");
    });
    assert_eq!(fake.plugin().status.phase, SyncPhase::Idle);

    world.fs.set_unreadable("sync-state/todos.json", true);
    world.put_own_file(
        "sync-local/links.json",
        serde_json::to_vec(&json!({
            "items": [
                { "id": "l-1", "url": "https://rust-lang.org", "title": "Rust", "sortKey": "M" },
                { "id": "l-2", "url": "https://fuyu.app", "title": "Fuyu", "sortKey": "U" }
            ],
            "tombstones": []
        }))
        .unwrap(),
    );
    fake.pass(5_000);
    world.round(&mut fake, |fake| {
        fake.command("sync-now");
    });
    let todos_cat = fake
        .plugin()
        .status
        .categories
        .iter()
        .find(|c| c.category == SyncCategory::Todos)
        .unwrap();
    assert_eq!(todos_cat.state, CategoryState::Error);
    let links_cat = fake
        .plugin()
        .status
        .categories
        .iter()
        .find(|c| c.category == SyncCategory::Links)
        .unwrap();
    assert_eq!(links_cat.state, CategoryState::Ok);
    world.fs.set_unreadable("sync-state/todos.json", false);
}

#[test]
fn large_5000_items_over_4mb_sync_and_16mb_oversize_guard() {
    let cloud = "/cloud/LargeSync";
    let world_a = TestWorld::default();
    setup_cloud_dir(&world_a, cloud);
    configure_folder(&world_a, cloud);
    world_a.put_own_file(
        "sync-device.json",
        br#"{"deviceId":"deva000000000001","createdAt":1800000000000}"#.to_vec(),
    );

    let padding = "x".repeat(780);
    let mut big_items = Vec::with_capacity(5_000);
    for idx in 0..5_000 {
        big_items.push(json!({
            "id": format!("item-{idx:05}"),
            "url": format!("https://docs.example.com/articles/{idx:05}?pad={padding}"),
            "title": format!("Knowledge Article #{idx:05}"),
            "sortKey": format!("K{idx:05}")
        }));
    }
    let mirror_bytes =
        serde_json::to_vec(&json!({ "items": big_items, "tombstones": [] })).unwrap();
    assert!(mirror_bytes.len() > 4 * 1024 * 1024);
    world_a.put_own_file("sync-local/links.json", mirror_bytes);

    let mut fake_a = world_a.boot("en");
    fire_timer(&mut fake_a, STARTUP_TIMER);
    assert_eq!(fake_a.plugin().status.phase, SyncPhase::Idle);

    let uploaded = world_a
        .raw_fs
        .file(&format!("{cloud}/fuyu-sync/devices/deva000000000001/links.json"))
        .unwrap();
    assert!(uploaded.len() > 4 * 1024 * 1024);
    assert!(world_a.timer.waits().iter().filter(|&&w| w == 0).count() >= 5);

    let world_b = TestWorld::default();
    copy_cloud_tree(&world_a, &world_b, cloud);
    configure_folder(&world_b, cloud);
    world_b.put_own_file(
        "sync-device.json",
        br#"{"deviceId":"devb000000000002","createdAt":1800000000000}"#.to_vec(),
    );
    let mut fake_b = world_b.boot("en");
    fire_timer(&mut fake_b, STARTUP_TIMER);
    assert_eq!(fake_b.plugin().status.phase, SyncPhase::Idle);

    let merged_b: Value =
        serde_json::from_slice(&world_b.own_file("sync-local/links.json").unwrap()).unwrap();
    assert_eq!(merged_b["entries"].as_object().unwrap().len(), 5_000);

    world_b
        .fs
        .set_oversized(&format!("{cloud}/{META_FILE}"), Some(20 * 1024 * 1024));
    fake_b.pass(5_000);
    fake_b.command("sync-now");
    assert_eq!(fake_b.plugin().status.phase, SyncPhase::Error);
    let settings = Surface::new(Point::Settings, SETTINGS_PAGE);
    let rendered_lines = fake_b.texts(&settings).join("\n");
    assert!(rendered_lines.contains("16 MB"));
}

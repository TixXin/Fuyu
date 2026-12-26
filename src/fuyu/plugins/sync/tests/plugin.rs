mod world;

use fuyu_plugin::api::{Closed, Frame, Inbound, Point};
use fuyu_plugin::fake::{LOCALES, assert_texts};
use fuyu_plugin::view::check;
use fuyu_plugin::{Plugin, Surface};
use fuyu_system_base::timer::Due;
use fuyu_system_data::fs::{At, Fs, KnownDirs};
use fuyu_system_input::clipboard::Data as ClipData;
use serde_json::json;
use sync::{
    BAR_ID, CLEAR_RECOVERY_TIMER, CONFIRM_BANNER, LOCKED_BANNER, PAGE, PULL_TIMER, PUSH_TIMER,
    SETTINGS_PAGE, STARTUP_TIMER, Sync,
    config::{
        EncryptionState, SyncBackendKind, SyncConfig,
        SyncPhase, WEBDAV_PASSWORD_SECRET,
    },
    crypto::KdfStrength,
    e2ee::enable_encryption,
    transport::RateBudget,
};
use world::{FIXED_NOW_MS, TEST_PLUGIN, TestWorld, call};

fn futures_poll<F: std::future::Future>(fut: F) -> F::Output {
    let mut pinned = std::pin::pin!(fut);
    let waker = std::task::Waker::noop();
    let mut cx = std::task::Context::from_waker(waker);
    match pinned.as_mut().poll(&mut cx) {
        std::task::Poll::Ready(val) => val,
        std::task::Poll::Pending => panic!("expected immediate future"),
    }
}

fn fire_timer(fake: &mut fuyu_plugin::fake::Fake<Sync>, id: &str) {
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

#[test]
fn texts_match_and_all_surfaces_pass_audit_across_locales_and_narrow_frame() {
    assert_texts(Sync::TEXT);

    let main_page = Surface::page(PAGE);
    let settings_page = Surface::new(Point::Settings, SETTINGS_PAGE);
    let bar_surface = Surface::new(Point::Collapsed, BAR_ID);
    let confirm_surface = Surface::new(Point::Banner, CONFIRM_BANNER);
    let locked_surface = Surface::new(Point::Banner, LOCKED_BANNER);

    for locale in LOCALES {
        let world_empty = TestWorld::default();
        let mut fake = world_empty.boot(locale);
        fake.audit(&main_page);
        fake.audit(&settings_page);

        fake.send(Inbound::Render {
            id: 999,
            surface: main_page.clone(),
            frame: Frame {
                width: 320,
                height: 440,
                dark: true,
            },
        });
        let narrow_node = fake.render(&settings_page);
        check(&narrow_node).unwrap();

        let cloud = "/cloud/AuditSync";
        let world_active = TestWorld::default();
        let _ = futures_poll(world_active.raw_fs.create_dir(
            fuyu_plugin::api::Caller::default(),
            At {
                path: cloud.into(),
            },
        ));
        world_active.put_own_file(
            "sync-config.json",
            serde_json::to_vec(&SyncConfig {
                version: 1,
                backend: Some(SyncBackendKind::Folder),
                folder: Some(cloud.into()),
                ..SyncConfig::default()
            })
            .unwrap(),
        );
        world_active.todos.put_local("a-1", "Prepare slides", false);
        let mut fake_active = world_active.boot(locale);
        world_active.round(&mut fake_active, |fake| fire_timer(fake, STARTUP_TIMER));

        world_active.raw_fs.put(
            &format!("{cloud}/fuyu-sync/devices/peer000000000002/device.json"),
            serde_json::to_vec(&json!({
                "deviceId": "peer000000000002",
                "name": "Office Workstation",
                "platform": "macos",
                "appVersion": "0.1.0",
                "lastSyncAt": FIXED_NOW_MS
            }))
            .unwrap(),
        );
        world_active.round(&mut fake_active, |fake| {
            fake.command("sync-now");
        });
        fake_active.audit(&main_page);
        fake_active.audit(&settings_page);
        let dev_rows = fake_active.row_texts(&settings_page, "devices", 0, 10);
        assert!(dev_rows.iter().any(|t| t.contains("Office Workstation")));

        let missing_btn = if locale == "en" {
            "Enable encryption…"
        } else {
            "开启端到端加密…"
        };
        fake_active.click(&settings_page, missing_btn);
        fake_active.audit(&settings_page);

        let world_missing = TestWorld::default();
        world_missing.put_own_file(
            "sync-config.json",
            serde_json::to_vec(&SyncConfig {
                version: 1,
                backend: Some(SyncBackendKind::Folder),
                folder: Some("/unmounted/CloudDrive".into()),
                ..SyncConfig::default()
            })
            .unwrap(),
        );
        let mut fake_missing = world_missing.boot(locale);
        fire_timer(&mut fake_missing, STARTUP_TIMER);
        fake_missing.audit(&main_page);
        fake_missing.audit(&settings_page);
        let joined = fake_missing.texts(&settings_page).join("\n");
        if locale == "en" {
            assert!(joined.contains("Sync folder \"/unmounted/CloudDrive\" is not available"));
        } else {
            assert!(joined.contains("找不到同步文件夹「/unmounted/CloudDrive」"));
        }

        let world_confirm = TestWorld::default();
        world_confirm.put_own_file(
            "sync-config.json",
            serde_json::to_vec(&SyncConfig {
                version: 1,
                backend: Some(SyncBackendKind::Folder),
                folder: Some("/cloud/ConfirmDir".into()),
                ..SyncConfig::default()
            })
            .unwrap(),
        );
        let mut fake_confirm = world_confirm.boot_with_state(locale, json!({ "imported": true }));
        world_confirm.put_own_file(
            "sync-encrypted.json",
            br#"{"folder:/cloud/ConfirmDir":"0123456789ab"}"#.to_vec(),
        );
        let _ = futures_poll(world_confirm.raw_fs.create_dir(
            fuyu_plugin::api::Caller::default(),
            At {
                path: "/cloud/ConfirmDir".into(),
            },
        ));
        fire_timer(&mut fake_confirm, STARTUP_TIMER);
        assert_eq!(fake_confirm.plugin().status.phase, SyncPhase::NeedsConfirm);
        fake_confirm.audit(&main_page);
        fake_confirm.audit(&settings_page);
        fake_confirm.audit(&bar_surface);
        fake_confirm.audit(&confirm_surface);

        let world_locked = TestWorld::default();
        let _ = futures_poll(world_locked.raw_fs.create_dir(
            fuyu_plugin::api::Caller::default(),
            At {
                path: "/cloud/LockedDir".into(),
            },
        ));
        world_locked.put_own_file(
            "sync-config.json",
            serde_json::to_vec(&SyncConfig {
                version: 1,
                backend: Some(SyncBackendKind::Folder),
                folder: Some("/cloud/LockedDir".into()),
                ..SyncConfig::default()
            })
            .unwrap(),
        );
        futures_poll(enable_encryption(
            world_locked.e2ee_deps(),
            "locked-audit-passphrase".into(),
            KdfStrength {
                memory_kib: 8_192,
                iterations: 1,
                parallelism: 1,
            },
            FIXED_NOW_MS,
            RateBudget::new(),
        ))
        .unwrap();
        let world_locked_peer = TestWorld::with_shared_fs(std::sync::Arc::clone(&world_locked.raw_fs));
        world_locked_peer.put_own_file(
            "sync-config.json",
            serde_json::to_vec(&SyncConfig {
                version: 1,
                backend: Some(SyncBackendKind::Folder),
                folder: Some("/cloud/LockedDir".into()),
                ..SyncConfig::default()
            })
            .unwrap(),
        );
        let mut fake_locked = world_locked_peer.boot(locale);
        fire_timer(&mut fake_locked, STARTUP_TIMER);
        assert_eq!(fake_locked.plugin().status.phase, SyncPhase::Locked);
        fake_locked.audit(&main_page);
        fake_locked.audit(&settings_page);
        fake_locked.audit(&bar_surface);
        fake_locked.audit(&locked_surface);
        fake_locked.close_banner(LOCKED_BANNER, Closed::Dismissed);
        assert!(fake_locked.banner(LOCKED_BANNER).is_none());
    }
}

#[test]
fn timers_stopped_credentials_reveal_and_recovery_key_export_and_clipboard_clear() {
    let world = TestWorld::default();
    world.raw_fs.set_known(KnownDirs {
        downloads: Some("/users/alice/Downloads".into()),
        ..KnownDirs::default()
    });
    world
        .secrets
        .put(TEST_PLUGIN, WEBDAV_PASSWORD_SECRET, "saved-dav-pw");
    world.seed_key(&[0x55; 32]);
    world.put_own_file(
        "sync-config.json",
        br#"{"version":1,"backend":"off","webdav":{"url":"https://dav.example.com/sync/","username":"alice"}}"#.to_vec(),
    );

    let mut fake = world.boot("en");
    assert_eq!(world.timer.set_for(STARTUP_TIMER), Some(2_000));
    assert_eq!(world.timer.set_for(PULL_TIMER), Some(300_000));

    assert_eq!(fake.plugin().status.phase, SyncPhase::Off);
    assert!(fake.plugin().status.encryption.has_local_key);
    assert!(
        fake.plugin()
            .status
            .webdav
            .as_ref()
            .unwrap()
            .has_password
    );
    let settings = Surface::new(Point::Settings, SETTINGS_PAGE);
    let stopped_texts = fake.texts(&settings).join("\n");
    assert!(stopped_texts.contains("Data key is saved in this computer's credential store"));

    let sync_dir = "/users/alice/FuyuSync";
    let _ = futures_poll(world.raw_fs.create_dir(
        fuyu_plugin::api::Caller::default(),
        At {
            path: sync_dir.into(),
        },
    ));
    fake.fill(&settings, "folderPath", sync_dir);
    assert_eq!(fake.plugin().status.backend, SyncBackendKind::Folder);

    fake.click(&settings, "Show in folder");
    assert_eq!(world.shell.revealed(), vec![vec![sync_dir.to_owned()]]);

    call(&mut fake, "offer", serde_json::json!({ "store": "todos" }));
    call(&mut fake, "changed", serde_json::json!({ "store": "todos" }));
    assert_eq!(world.timer.set_for(PUSH_TIMER), Some(5_000));

    world.todos.put_local("bg-1", "Background wake sync", false);
    world.round(&mut fake, |fake| {
        fake.emit(fuyu_system_machine::power::PowerV1::wake(), &());
    });
    let own_todos = format!(
        "{sync_dir}/fuyu-sync/devices/{}/todos.json",
        fake.plugin().status.device_id.as_ref().unwrap()
    );
    assert_eq!(fake.plugin().status.phase, SyncPhase::NeedsConfirm);
    assert!(world.raw_fs.file(&own_todos).is_none());
    world.round(&mut fake, |fake| {
        fake.click(&settings, "Continue unencrypted");
    });
    assert!(world.raw_fs.file(&own_todos).is_some());

    futures_poll(enable_encryption(
        world.e2ee_deps(),
        "recovery-test-passphrase".into(),
        KdfStrength {
            memory_kib: 8_192,
            iterations: 1,
            parallelism: 1,
        },
        FIXED_NOW_MS,
        RateBudget::new(),
    ))
    .unwrap();
    world.round(&mut fake, |fake| {
        fake.command("sync-now");
    });
    assert_eq!(
        fake.plugin().status.encryption.state,
        EncryptionState::Unlocked
    );

    world.round(&mut fake, |fake| {
        fake.click(&settings, "Copy recovery key");
    });
    let copied = match world.clipboard.content().text {
        Some(ClipData::Inline(t)) => t,
        _ => panic!("expected recovery key in clipboard"),
    };
    assert!(copied.starts_with("FUYU-"));
    assert_eq!(world.timer.set_for(CLEAR_RECOVERY_TIMER), Some(60_000));

    fake.pass(60_000);
    fire_timer(&mut fake, CLEAR_RECOVERY_TIMER);
    let after_clear = match world.clipboard.content().text {
        Some(ClipData::Inline(t)) => t,
        _ => String::new(),
    };
    assert!(!after_clear.contains("FUYU-"));

    world.round(&mut fake, |fake| {
        fake.click(&settings, "Save recovery key file");
    });
    world.round(&mut fake, |fake| {
        fake.click(&settings, "Save recovery key file");
    });
    let first_file = world
        .raw_fs
        .file("/users/alice/Downloads/fuyu-sync-recovery-key-2027-01-15.txt")
        .unwrap();
    let second_file = world
        .raw_fs
        .file("/users/alice/Downloads/fuyu-sync-recovery-key-2027-01-15 (2).txt")
        .unwrap();
    assert!(String::from_utf8_lossy(&first_file).contains("FUYU-"));
    assert!(String::from_utf8_lossy(&second_file).contains("FUYU-"));

    let main_page = Surface::page(PAGE);
    world.round(&mut fake, |fake| {
        fake.click(&main_page, "Sync settings");
    });
    assert_eq!(world.island.settings_asked(), vec![""]);
    world.round(&mut fake, |fake| {
        fake.command("open");
    });
}

fn folder_config(world: &TestWorld, folder: &str) {
    let config = SyncConfig {
        version: 1,
        backend: Some(SyncBackendKind::Folder),
        folder: Some(folder.into()),
        ..SyncConfig::default()
    };
    world.put_own_file("sync-config.json", serde_json::to_vec(&config).unwrap());
}

#[test]
fn until_the_first_round_the_device_list_says_it_is_being_read() {
    let world = TestWorld::default();
    folder_config(&world, "/cloud/FuyuSync");
    let mut fake = world.boot_with_state("en", json!({ "imported": true }));
    let shown = fake.texts(&Surface::new(Point::Settings, SETTINGS_PAGE)).join("\n");
    assert!(shown.contains("Reading…"), "{shown}");
}

#[test]
fn a_round_that_cannot_read_the_folder_says_why_and_offers_to_sync_now() {
    let world = TestWorld::default();
    folder_config(&world, "/unmounted/CloudDrive");
    let mut fake = world.boot_with_state("en", json!({ "imported": true }));
    fire_timer(&mut fake, STARTUP_TIMER);
    let shown = fake.texts(&Surface::new(Point::Settings, SETTINGS_PAGE)).join("\n");
    assert!(!shown.contains("Reading…"), "{shown}");
    assert!(shown.contains("Sync folder is temporarily unavailable"), "{shown}");
    assert!(shown.matches("Sync now").count() >= 2, "{shown}");
}

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use center_pattern::config::Pattern;
use center_pattern::mood::CenterMood;
use center_pattern::{CENTER, CenterPattern, MANAGE, PETS_LIST, ScanState};
use fuyu_contracts_agents::agents::AgentsV1;
use fuyu_contracts_agents::{Session, Status};
use fuyu_contracts_media::media::{MediaV1, Now as MediaNow, Player};
use fuyu_contracts_plugins::commands::{CommandsV1, FakeCommands, Plugin as InstalledPlugin};
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Frame, Inbound};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{Node, check};
use fuyu_plugin::{Plugin, Point, Surface};
use fuyu_system_base::blob::{BlobV1, FakeBlob, Id as BlobId};
use fuyu_system_base::timer::{Due, FakeTimer, Now as TimerNow, TimerV1};
use fuyu_system_data::fs::{
    At, Contents, Edit, FakeFs, Fs, FsV1, KnownDirs, Listing, Put, Read, Remove, Rename, Stat,
    Status as FsStatus,
};
use fuyu_system_image::image::{FakeImage, ImageV1, Step};
use fuyu_system_image::{Code, Error as ImageError};
use fuyu_system_legacy::{FakeLegacy, Home, Legacy, LegacyV1, Settings, Wanted};
use serde_json::{Value, json};

const CARGO: &str = include_str!("../Cargo.toml");

fn webp_vp8l(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"RIFF\x00\x00\x00\x00WEBPVP8L\x00\x00\x00\x00\x2f".to_vec();
    bytes.extend(((width - 1) | ((height - 1) << 14) | (1 << 28)).to_le_bytes());
    bytes.extend([0; 5]);
    bytes
}

fn center_surface() -> Surface {
    Surface::new(Point::Center, CENTER)
}

fn manage_surface() -> Surface {
    Surface::new(Point::Settings, MANAGE)
}

struct Rig {
    fs: Arc<FakeFs>,
    timer: Arc<FakeTimer>,
    blob: Arc<FakeBlob>,
    image: Arc<FakeImage>,
    commands: Arc<FakeCommands>,
    legacy: Arc<FakeLegacy>,
}

impl Rig {
    fn new() -> Self {
        let blob = Arc::new(FakeBlob::default());
        let image = Arc::new(FakeImage::keeping(blob.clone()));
        let fs = Arc::new(FakeFs::default());
        fs.set_known(KnownDirs {
            home: Some("/home".to_owned()),
            data: Some("/data".to_owned()),
            ..KnownDirs::default()
        });
        let commands = Arc::new(FakeCommands::default());
        commands.set_plugins(vec![
            InstalledPlugin { id: "@fuyu/agents".into(), title: "Agents".into(), on: true },
            InstalledPlugin { id: "@fuyu/music".into(), title: "Music".into(), on: true },
        ]);
        Self {
            fs,
            timer: Arc::new(FakeTimer::default()),
            blob,
            image,
            commands,
            legacy: Arc::new(FakeLegacy::default()),
        }
    }

    fn fake(&self) -> Fake<CenterPattern> {
        Fake::new()
            .manifest(CARGO)
            .serve::<FsV1>(self.fs.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<BlobV1>(self.blob.clone())
            .serve::<ImageV1>(self.image.clone())
            .serve::<CommandsV1>(self.commands.clone())
            .serve::<LegacyV1>(self.legacy.clone())
    }
}

fn put_pet(fs: &FakeFs, root: &str, id: &str, name: &str) {
    fs.put(
        &format!("{root}/{id}/pet.json"),
        format!("{{\"displayName\":\"{name}\"}}"),
    );
    fs.put(&format!("{root}/{id}/spritesheet.webp"), webp_vp8l(1536, 1872));
}

fn render_image_asset(fake: &mut Fake<CenterPattern>) -> Option<String> {
    match fake.render(&center_surface()) {
        Node::Image(img) => Some(img.asset),
        _ => None,
    }
}

#[test]
fn texts_match_and_builtin_patterns_react_to_agents_music_and_plugin_shutdown() {
    assert_texts(CenterPattern::TEXT);
    let rig = Rig::new();
    let mut fake = rig.fake().setting("pattern", "mark").start();

    assert_eq!(render_image_asset(&mut fake).as_deref(), Some("assets/patterns/mark-idle.svg"));

    let now = fake.now();
    fake.emit(
        MediaV1::now(),
        &MediaNow {
            player: Some(Player {
                id: "p1".into(),
                name: "Music".into(),
                playing: true,
                ..Player::default()
            }),
            ..MediaNow::default()
        },
    );
    assert_eq!(render_image_asset(&mut fake).as_deref(), Some("assets/patterns/mark-running.svg"));

    fake.emit(
        AgentsV1::sessions(),
        &vec![Session {
            id: "s1".into(),
            status: Status::Waiting,
            updated_ms: now,
            ..Session::default()
        }],
    );
    assert_eq!(render_image_asset(&mut fake).as_deref(), Some("assets/patterns/mark-waiting.svg"));

    fake.emit(
        AgentsV1::sessions(),
        &vec![Session {
            id: "s1".into(),
            status: Status::Done,
            updated_ms: now,
            ..Session::default()
        }],
    );
    assert_eq!(render_image_asset(&mut fake).as_deref(), Some("assets/patterns/mark-done.svg"));
    assert!(rig.timer.set_ids().contains(&"mood-change".to_owned()));

    fake.pass(3_000);
    let fired = i64::try_from(fake.now()).unwrap();
    fake.emit(
        TimerV1::due(),
        &Due {
            id: "mood-change".into(),
            seq: 1,
            due_ms: fired,
            fired_ms: fired,
            missed: false,
        },
    );
    assert_eq!(render_image_asset(&mut fake).as_deref(), Some("assets/patterns/mark-running.svg"));

    rig.commands.set_plugins(vec![InstalledPlugin {
        id: "@fuyu/agents".into(),
        title: "Agents".into(),
        on: true,
    }]);
    fake.emit(CommandsV1::changed(), &());
    assert!(!fake.plugin().music_playing);
    assert_eq!(render_image_asset(&mut fake).as_deref(), Some("assets/patterns/mark-idle.svg"));

    fake.emit(
        AgentsV1::sessions(),
        &vec![Session {
            id: "s2".into(),
            status: Status::Working,
            updated_ms: fake.now(),
            ..Session::default()
        }],
    );
    assert_eq!(render_image_asset(&mut fake).as_deref(), Some("assets/patterns/mark-running.svg"));
    rig.commands.set_plugins(Vec::new());
    fake.emit(CommandsV1::changed(), &());
    assert!(fake.plugin().sessions.is_empty());
    assert_eq!(render_image_asset(&mut fake).as_deref(), Some("assets/patterns/mark-idle.svg"));
}

#[test]
fn night_doze_switches_on_time_and_timezone_change() {
    let rig = Rig::new();
    let hour_ms = 3_600_000_u64;
    let base_day = 1_800_000_000_000_u64 - (1_800_000_000_000_u64 % (24 * hour_ms));
    let utc_1530 = base_day + 15 * hour_ms + 30 * 60_000;
    let mut fake = rig
        .fake()
        .at(utc_1530)
        .utc_offset(480)
        .setting("pattern", "mark")
        .setting("jellyfishNightDoze", true)
        .start();

    assert_eq!(render_image_asset(&mut fake).as_deref(), Some("assets/patterns/mark-sleep.svg"));

    fake.emit(
        TimerV1::clock(),
        &TimerNow {
            unix_ms: i64::try_from(utc_1530).unwrap(),
            utc_offset_minutes: 0,
        },
    );
    assert_eq!(render_image_asset(&mut fake).as_deref(), Some("assets/patterns/mark-idle.svg"));
}

#[test]
fn pet_crops_mood_row_releases_old_blobs_and_falls_back_when_missing_or_broken() {
    let rig = Rig::new();
    put_pet(&rig.fs, "/home/.codex/pets", "xiaoba", "小八");
    let mut fake = rig.fake().setting("pattern", "pet").setting("pet", "xiaoba").start();

    let asset = render_image_asset(&mut fake).expect("pet renders blob image");
    assert!(asset.starts_with("blob:"), "{asset}");
    let first_blob: u64 = asset.strip_prefix("blob:").unwrap().parse().unwrap();
    let runs = rig.image.runs();
    assert_eq!(runs.len(), 1);
    assert!(matches!(runs[0].steps[0], Step::Crop(rect) if rect.y == 0 && rect.height == 208));

    fake.emit(
        AgentsV1::sessions(),
        &vec![Session {
            id: "s".into(),
            status: Status::Waiting,
            updated_ms: fake.now(),
            ..Session::default()
        }],
    );
    let next_asset = render_image_asset(&mut fake).expect("waiting mood crops new blob");
    let second_blob: u64 = next_asset.strip_prefix("blob:").unwrap().parse().unwrap();
    assert_ne!(first_blob, second_blob);
    let runs = rig.image.runs();
    assert_eq!(runs.len(), 2);
    assert!(matches!(runs[1].steps[0], Step::Crop(rect) if rect.y == 6 * 208));

    let old_gone = {
        use std::future::Future;
        use std::pin::pin;
        use std::task::{Context, Poll, Waker};
        let fut = fuyu_system_base::blob::Blob::size(
            &*rig.blob,
            Caller::of(&Arc::from("test-plugin")),
            BlobId { id: first_blob },
        );
        match pin!(fut).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(res) => res.is_err(),
            Poll::Pending => false,
        }
    };
    assert!(old_gone, "previous mood blob must be released");

    rig.image.set_failure(Some(ImageError::new(Code::Invalid, "corrupt")));
    fake.emit(
        AgentsV1::sessions(),
        &vec![Session {
            id: "s".into(),
            status: Status::Failed,
            updated_ms: fake.now(),
            ..Session::default()
        }],
    );
    assert_eq!(render_image_asset(&mut fake).as_deref(), Some("assets/patterns/eyes.svg"));
    let texts = fake.texts(&manage_surface());
    assert!(texts.iter().any(|t| t.contains("无法读取")), "{texts:?}");

    rig.image.set_failure(None);
    fake.fill(&manage_surface(), "pet", "ghost");
    assert_eq!(render_image_asset(&mut fake).as_deref(), Some("assets/patterns/eyes.svg"));
    let texts = fake.texts(&manage_surface());
    assert!(texts.iter().any(|t| t.contains("ghost")), "{texts:?}");

    let _saved = fake.stop();
}

#[test]
fn pet_loading_leaves_center_blank_until_scan_finishes() {
    let mut fake = Fake::<CenterPattern>::new()
        .manifest(CARGO)
        .setting("pattern", "pet")
        .setting("pet", "xiaoba")
        .start();
    assert_eq!(fake.plugin().scan_state, ScanState::Scanning);
    match fake.render(&center_surface()) {
        Node::Stack(stack) => assert!(stack.children.is_empty()),
        other => panic!("expected blank stack while loading, got {other:?}"),
    }
}

#[test]
fn settings_ui_supports_zh_en_narrow_empty_rescan_and_tile_pick() {
    let rig = Rig::new();
    let mut fake_empty = rig.fake().start();
    let zh_texts = fake_empty.texts(&manage_surface());
    assert!(zh_texts.iter().any(|t| t.contains("还没有找到宠物")), "{zh_texts:?}");

    let mut fake_en = rig.fake().locale("en").start();
    let en_texts = fake_en.texts(&manage_surface());
    assert!(en_texts.iter().any(|t| t.contains("No pets found")), "{en_texts:?}");

    put_pet(&rig.fs, "/data/pets", "mochi", "Mochi");
    fake_en.command("rescan");
    let rows = fake_en.rows(&manage_surface(), PETS_LIST, 0, 10);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, "mochi");

    fake_en.tap(&manage_surface(), "mochi");
    assert_eq!(fake_en.plugin().override_pattern, Some(Pattern::Pet));
    assert_eq!(fake_en.plugin().override_pet.as_deref(), Some("mochi"));

    fake_en.fill(&manage_surface(), "size", 28.0);
    assert_eq!(fake_en.plugin().override_size, Some(28));

    fake_en.fill(&manage_surface(), "nightDoze", true);
    assert_eq!(fake_en.plugin().override_night_doze, Some(true));

    fake_en.fill(&manage_surface(), "rescan", Value::Null);
    let after = fake_en.texts(&manage_surface());
    assert!(after.iter().any(|t| t.contains("Rescanned: 1 pets found.")), "{after:?}");

    let saved = fake_en.stop();
    let mut restarted = rig.fake().locale("en").state(saved).start();
    assert_eq!(restarted.plugin().override_pet.as_deref(), Some("mochi"));

    let narrow = Frame { width: 300, height: 420, dark: false };
    let narrow_node = restarted.plugin().view(&manage_surface(), &{
        let _ = narrow;
        fuyu_plugin::Env::default()
    });
    assert!(check(&narrow_node).is_ok());

    let id = 999_001;
    restarted.send(Inbound::Render {
        id,
        surface: manage_surface(),
        frame: narrow,
    });
    assert_eq!(restarted.plugin().center_mood(&fuyu_plugin::Env::default()), CenterMood::Idle);
}

#[test]
fn legacy_migration_imports_once_and_retries_when_incomplete() {
    let rig = Rig::new();
    rig.legacy.set_home("/old/.fuyu");
    rig.legacy.put("fuyu-settings", r#"{"jellyfishNightDoze":true}"#);
    rig.legacy.set_incomplete(true);
    rig.fs.put(
        "/old/.fuyu/plugins-v3/plugins.yml",
        "- id: center-pattern\n  enabled: true\n  config:\n    pattern: cat\n    pet: dimo\n    size: 20\n",
    );
    put_pet(&rig.fs, "/old/.fuyu/pets", "dimo", "Dimo");

    let mut incomplete = rig.fake().start();
    assert!(!incomplete.plugin().imported);
    assert!(rig.legacy.carried().is_empty());

    let saved = incomplete.stop();
    rig.legacy.set_incomplete(false);
    let mut complete = rig.fake().state(saved).start();
    assert!(complete.plugin().imported);
    let carried = rig.legacy.carried();
    assert_eq!(carried.get("pattern"), Some(&json!("cat")));
    assert_eq!(carried.get("pet"), Some(&json!("dimo")));
    assert_eq!(carried.get("size"), Some(&json!(20)));
    assert_eq!(carried.get("jellyfishNightDoze"), Some(&json!(true)));
    assert!(complete.plugin().pets.iter().any(|pet| pet.id == "dimo"));

    let saved2 = complete.stop();
    rig.legacy.put("fuyu-settings", r#"{"jellyfishNightDoze":false}"#);
    let again = rig.fake().state(saved2).start();
    assert!(again.plugin().imported);
    assert_eq!(rig.legacy.carried().get("jellyfishNightDoze"), Some(&json!(true)));
}

struct FailingFs;

impl Fs for FailingFs {
    fn read(&self, _: Caller, _: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        Box::pin(async { Err(Failure::new("io", "disk offline")) })
    }

    fn write(&self, _: Caller, _: Put) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new("io", "disk offline")) })
    }

    fn edit(&self, _: Caller, _: Edit) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new("io", "disk offline")) })
    }

    fn undo(&self, _: Caller, _: At) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async { Err(Failure::new("io", "disk offline")) })
    }

    fn append(&self, _: Caller, _: Put) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new("io", "disk offline")) })
    }

    fn list(&self, _: Caller, _: At) -> BoxFuture<'_, Result<Listing, Failure>> {
        Box::pin(async { Err(Failure::new("io", "disk offline")) })
    }

    fn stat(&self, _: Caller, _: Stat) -> BoxFuture<'_, Result<Vec<FsStatus>, Failure>> {
        Box::pin(async { Err(Failure::new("io", "disk offline")) })
    }

    fn create_dir(&self, _: Caller, _: At) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new("io", "disk offline")) })
    }

    fn rename(&self, _: Caller, _: Rename) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new("io", "disk offline")) })
    }

    fn remove(&self, _: Caller, _: Remove) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new("io", "disk offline")) })
    }

    fn trash(&self, _: Caller, _: At) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Err(Failure::new("io", "disk offline")) })
    }

    fn known_dirs(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<KnownDirs, Failure>> {
        Box::pin(async { Ok(KnownDirs::default()) })
    }
}

#[test]
fn scan_failure_shows_error_state_and_manifest_setting_overrides_page_override() {
    let mut failing = Fake::<CenterPattern>::new()
        .manifest(CARGO)
        .serve::<FsV1>(Arc::new(FailingFs))
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    assert_eq!(failing.plugin().scan_state, ScanState::Failed("disk offline".to_owned()));
    let texts = failing.texts(&manage_surface());
    assert!(texts.iter().any(|t| t.contains("读不到宠物列表")), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("disk offline")), "{texts:?}");

    let rig = Rig::new();
    let mut fake = rig.fake().setting("pattern", "eyes").start();
    fake.fill(&manage_surface(), "pattern", "cat");
    assert_eq!(render_image_asset(&mut fake).as_deref(), Some("assets/patterns/cat.svg"));

    let mut next_settings = std::collections::BTreeMap::new();
    next_settings.insert("pattern".to_owned(), json!("bird"));
    next_settings.insert("pet".to_owned(), json!("xiaoba"));
    next_settings.insert("size".to_owned(), json!(24));
    next_settings.insert("jellyfishNightDoze".to_owned(), json!(false));
    fake.send(Inbound::Settings { values: next_settings });
    assert_eq!(fake.plugin().override_pattern, None);
    assert_eq!(render_image_asset(&mut fake).as_deref(), Some("assets/patterns/bird.svg"));
}

struct RefusingLegacy {
    inner: FakeLegacy,
    refuse: AtomicBool,
}

impl Legacy for RefusingLegacy {
    fn home(&self, caller: Caller, params: ()) -> BoxFuture<'_, Result<Home, Failure>> {
        self.inner.home(caller, params)
    }

    fn settings(&self, caller: Caller, wanted: Wanted) -> BoxFuture<'_, Result<Settings, Failure>> {
        self.inner.settings(caller, wanted)
    }

    fn adopt_secrets(&self, caller: Caller, params: ()) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        self.inner.adopt_secrets(caller, params)
    }

    fn adopt_settings(&self, caller: Caller, values: BTreeMap<String, Value>) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        if self.refuse.load(Ordering::SeqCst) {
            return Box::pin(async { Err(Failure::new("busy", "settings are closing")) });
        }
        self.inner.adopt_settings(caller, values)
    }
}

#[test]
fn settings_that_were_not_written_are_carried_again_and_defaults_are_left_out() {
    let rig = Rig::new();
    let legacy = Arc::new(RefusingLegacy { inner: FakeLegacy::default(), refuse: AtomicBool::new(true) });
    legacy.inner.set_home("/old/.fuyu");
    legacy.inner.put("fuyu-settings", r#"{"jellyfishNightDoze":false}"#);
    rig.fs.put(
        "/old/.fuyu/plugins-v3/plugins.yml",
        "- id: center-pattern\n  config:\n    pattern: eyes\n    pet: xiaoba\n    size: 20\n",
    );
    let start = |state: Option<Value>| {
        let fake = Fake::<CenterPattern>::new()
            .manifest(CARGO)
            .serve::<FsV1>(rig.fs.clone())
            .serve::<TimerV1>(rig.timer.clone())
            .serve::<BlobV1>(rig.blob.clone())
            .serve::<ImageV1>(rig.image.clone())
            .serve::<CommandsV1>(rig.commands.clone())
            .serve::<LegacyV1>(legacy.clone());
        match state {
            Some(state) => fake.state(state),
            None => fake,
        }
        .start()
    };

    let mut first = start(None);
    assert!(!first.plugin().imported);
    let saved = first.stop();

    legacy.refuse.store(false, Ordering::SeqCst);
    let second = start(Some(saved));
    assert!(second.plugin().imported);
    assert_eq!(legacy.inner.carried(), BTreeMap::from([("size".to_owned(), json!(20))]));
}

#[test]
fn every_surface_passes_the_shared_checks_with_and_without_pets() {
    for locale in LOCALES {
        for pattern in ["eyes", "bird", "orb", "cat", "mark", "pet"] {
            let rig = Rig::new();
            let mut fake = rig.fake().locale(locale).setting("pattern", pattern).start();
            fake.audit(&center_surface());
            fake.audit(&manage_surface());
            for n in 0..60 {
                put_pet(&rig.fs, "/data/pets", &format!("pet{n:02}"), &"长".repeat(80));
            }
            fake.command("rescan");
            fake.audit(&center_surface());
            fake.audit(&manage_surface());
        }
        let mut failing = Fake::<CenterPattern>::new()
            .manifest(CARGO)
            .locale(locale)
            .serve::<FsV1>(Arc::new(FailingFs))
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
            .start();
        failing.audit(&manage_surface());
    }
}

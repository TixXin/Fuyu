use std::sync::Arc;

use backup::snapshots::sha256_hex;
use backup::{Act, BANNER, Backup, HISTORY_LIST, KEPT_LIST, PAGE, SNAPSHOT_LIST};
use fuyu_contracts_plugins::backup::{Backup as KeptBackup, BackupsV1, FakeBackups, Reason};
use fuyu_contracts_plugins::commands::{Command, CommandsV1, FakeCommands, Plugin as InstalledPlugin};
use fuyu_plugin::api::UserAct;
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::Action;
use fuyu_plugin::{Failure, Plugin, Point, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, Now, TimerV1};
use fuyu_system_data::archive::{ArchiveV1, FakeArchive};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use serde_json::json;

const CARGO: &str = include_str!("../Cargo.toml");
const LEGACY_BACKUP_SAMPLE: &str = include_str!("samples/legacy-settings-backup.json");
const PROFILE_SAMPLE: &str = include_str!("samples/sample-profile.fuyu-profile");

struct World {
    fs: Arc<FakeFs>,
    timer: Arc<FakeTimer>,
    archive: Arc<FakeArchive>,
    shell: Arc<FakeShellIntegration>,
    legacy: Arc<FakeLegacy>,
    commands: Arc<FakeCommands>,
    backups: Arc<FakeBackups>,
}

impl World {
    fn new() -> Self {
        let fs = Arc::new(FakeFs::default());
        fs.set_known(KnownDirs::new()
            .with_downloads(Some("C:/Users/demo/Downloads".into()))
            .with_documents(Some("C:/Users/demo/Documents".into()))
            .with_home(Some("C:/Users/demo".into())));
        let legacy = Arc::new(FakeLegacy::default());
        legacy.set_home("C:/Users/demo/.fuyu");
        legacy.put("fuyu-locale", "zh-CN");
        legacy.put("fuyu-settings", r#"{"appearanceMode":"dark","islandMonitor":"DISPLAY1"}"#);
        legacy.put("fuyu-save-directory", "C:/Users/demo/Notes");
        let commands = Arc::new(FakeCommands::default());
        commands.set_plugins(vec![
            InstalledPlugin::new().with_id("@fuyu/todos".into()).with_title("To-dos".into()).with_on(true),
            InstalledPlugin::new().with_id("@fuyu/weather".into()).with_title("Weather".into()).with_on(false),
        ]);
        commands.set_commands(vec![Command::new()
            .with_plugin("@fuyu/todos".into())
            .with_id("add".into())
            .with_title("Add".into())
            .with_plugin_title("To-dos".into())
            .with_words(Vec::new())
            .with_key(Some("Ctrl+Alt+T".into()))
            .with_opens_island(true)
            .with_takes_selection(false)
            .with_takes_handed(false)]);
        Self {
            fs,
            timer: Arc::new(FakeTimer::default()),
            archive: Arc::new(FakeArchive::default()),
            shell: Arc::new(FakeShellIntegration::default()),
            legacy,
            commands,
            backups: Arc::new(FakeBackups::default()),
        }
    }

    fn fake(&self) -> Fake<Backup> {
        Fake::<Backup>::new()
            .manifest(CARGO)
            .serve::<FsV1>(self.fs.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<ArchiveV1>(self.archive.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<CommandsV1>(self.commands.clone())
            .serve::<BackupsV1>(self.backups.clone())
    }
}

fn kept(name: &str, reason: Reason) -> KeptBackup {
    let left_out = vec!["engine/data/link".to_owned()];
    KeptBackup::new().with_name(name.into()).with_version("1.0.0".into()).with_made_at(1_800_000_000_000).with_reason(reason).with_files(12).with_bytes(3_400_000).with_left_out(left_out)
}

fn page() -> Surface {
    Surface::new(Point::Settings, PAGE)
}

fn switch_tab(fake: &mut Fake<Backup>, tab: &str) {
    fake.act(
        &page(),
        UserAct::new(Action::of(&Act::Tab)).with_value(Some(tab.into())),
    );
}

#[test]
fn texts_match() {
    assert_texts(Backup::TEXT);
}

#[test]
fn audit_passes_across_all_tabs_and_states_in_both_locales() {
    for locale in LOCALES {
        let world = World::new();
        world.fs.put("C:/Users/demo/profile.fuyu-profile", PROFILE_SAMPLE.as_bytes());
        let todo_bytes = br#"{"version":2}"#;
        let ls_bytes = br#"{}"#;
        let manifest = json!({
            "version": 1,
            "fromVersion": "0.4.1",
            "toVersion": "0.4.2",
            "createdAt": 1_800_000_000_000i64,
            "localStorage": { "path": "local-storage.json", "size": ls_bytes.len(), "sha256": sha256_hex(ls_bytes) },
            "files": [{ "path": "todos.json", "size": todo_bytes.len(), "sha256": sha256_hex(todo_bytes) }],
            "skipped": ["clipboard-history.db"]
        });
        let snap_dir = "C:/Users/demo/.fuyu/backups/pre-update-0.4.1-20270115";
        world.fs.put(&format!("{snap_dir}/manifest.json"), manifest.to_string().as_bytes());
        world.fs.put(&format!("{snap_dir}/local-storage.json"), ls_bytes);
        world.fs.put(&format!("{snap_dir}/files/todos.json"), todo_bytes);
        world.fs.put(
            "C:/Users/demo/.fuyu/backups/restore-pending.json",
            br#"{"id":"pre-update-0.4.1-20270115"}"#,
        );
        world.fs.put("C:/Users/demo/.fuyu/plugins.broken-1900000000.json", b"{bad");

        let mut fake = world.fake().locale(locale).setting("scheduleEnabled", true).start();
        fake.show(&page());
        fake.audit(&page());

        fake.command("export-settings");
        fake.audit(&page());

        fake.command("run-scheduled");
        fake.audit(&page());
        fake.audit(&Surface::new(Point::Banner, BANNER));

        switch_tab(&mut fake, "import");
        fake.audit(&page());
        fake.fill(&page(), "pick", "C:/Users/demo/profile.fuyu-profile");
        fake.audit(&page());

        switch_tab(&mut fake, "snapshots");
        fake.audit(&page());
        world.backups.set_backups(vec![kept("20270115T080000123Z-1.0.0", Reason::Update), kept("x", Reason::BeforeRestore)]);
        switch_tab(&mut fake, "snapshots");
        fake.audit(&page());
    }
}

#[test]
fn manual_settings_and_profile_export_handle_collisions_and_reveal() {
    let world = World::new();
    let mut fake = world.fake().start();
    fake.show(&page());

    fake.click(&page(), "只备份设置");
    assert_eq!(fake.plugin().history.len(), 1);
    let first_path = fake.plugin().history[0].path.clone();
    assert!(first_path.starts_with("C:/Users/demo/Downloads/fuyu-settings-"));
    let first_raw = String::from_utf8(world.fs.file(&first_path).expect("written")).expect("utf8");
    let first_json: serde_json::Value = serde_json::from_str(&first_raw).expect("json");
    assert_eq!(first_json["app"], "fuyu");
    assert_eq!(first_json["version"], 1);
    assert_eq!(first_json["keys"]["fuyu-locale"], "zh-CN");

    fake.click(&page(), "在文件夹中显示");
    assert_eq!(world.shell.revealed(), vec![vec![first_path.clone()]]);

    fake.click(&page(), "只备份设置");
    assert_eq!(fake.plugin().history.len(), 2);
    let second_path = fake.plugin().history[0].path.clone();
    assert!(second_path.contains(" (2).json"));

    fake.click(&page(), "导出配置包");
    let profile_path = fake.plugin().history[0].path.clone();
    assert!(profile_path.ends_with(".fuyu-profile"));
    let profile_raw = String::from_utf8(world.fs.file(&profile_path).expect("profile")).expect("utf8");
    let profile_json: serde_json::Value = serde_json::from_str(&profile_raw).expect("json");
    assert_eq!(profile_json["format"], "fuyu-profile");
    assert!(profile_json["settings"].get("fuyu-save-directory").is_none());
    assert!(profile_json["settings"]["fuyu-settings"].get("islandMonitor").is_none());
    assert_eq!(profile_json["shortcuts"]["plugins"]["@fuyu/todos"]["add"], "Ctrl+Alt+T");

    let mut mac = world.fake().system("macos").locale("en").start();
    mac.show(&page());
    mac.click(&page(), "Settings only");
    assert!(mac.texts(&page()).iter().any(|t| t == "Show in Finder"));
}

#[test]
fn scheduled_backups_fire_prune_respect_pins_pack_zip_and_retry_on_error() {
    let world = World::new();
    world.archive.leave_out(&["locked.db"]);
    let mut fake = world
        .fake()
        .setting("scheduleEnabled", true)
        .setting("scheduleKeep", 2)
        .setting("scheduleIncludeZip", true)
        .start();
    fake.show(&page());
    assert!(world.timer.set_ids().contains(&"scheduled-backup".to_owned()));

    let due = Due::new("scheduled-backup".into(), 1, 0, 0).with_missed(false);
    assert_eq!(fake.emit(TimerV1::due(), &due), 1);
    assert_eq!(world.archive.asked().len(), 1);
    assert!(fake.banner(BANNER).is_some());
    assert!(fake.texts(&page()).iter().any(|t| t.contains("locked.db")));

    let first_id = fake.plugin().history[0].id.clone();
    fake.pick_row(&page(), HISTORY_LIST, &[&first_id], "置顶（不自动清理）");
    assert!(fake.plugin().history[0].pinned);

    fake.pass(60_000);
    fake.emit(TimerV1::due(), &due);
    fake.pass(60_000);
    fake.emit(TimerV1::due(), &due);
    fake.pass(60_000);
    fake.emit(TimerV1::due(), &due);

    assert!(fake.plugin().history.iter().any(|r| r.id == first_id && r.pinned));
    let unpinned_scheduled = fake
        .plugin()
        .history
        .iter()
        .filter(|r| r.kind == backup::model::BackupKind::Scheduled && !r.pinned)
        .count();
    assert_eq!(unpinned_scheduled, 2);

    fake.emit(TimerV1::clock(), &Now::new(fake.now() as i64, -300));
    assert_eq!(fake.plugin().screen.utc_offset_min, Some(-300));

    let empty_world = World::new();
    empty_world.fs.set_known(KnownDirs::default());
    let mut failing = empty_world.fake().setting("scheduleEnabled", true).start();
    failing.emit(TimerV1::due(), &due);
    assert_eq!(failing.plugin().schedule_failures, 1);
    assert!(empty_world.timer.set_ids().contains(&"scheduled-retry".to_owned()));
    assert_eq!(empty_world.timer.set_for("scheduled-retry"), Some(5_000));
    assert!(failing.banner(BANNER).is_some());
}

#[test]
fn deleting_history_uses_undo_toast_before_removing_file() {
    let world = World::new();
    let mut fake = world.fake().start();
    fake.show(&page());
    fake.click(&page(), "只备份设置");
    let rec = fake.plugin().history[0].clone();
    let toast_id = format!("delete-{}", rec.id);

    fake.pick_row(&page(), HISTORY_LIST, &[&rec.id], "删除");
    assert!(fake.toast(&page(), &toast_id).is_some());
    assert!(world.fs.file(&rec.path).is_some());

    fake.undo(&page(), &toast_id);
    assert!(fake.toast(&page(), &toast_id).is_none());
    assert_eq!(fake.plugin().history.len(), 1);
    assert!(world.fs.file(&rec.path).is_some());

    fake.pick_row(&page(), HISTORY_LIST, &[&rec.id], "删除");
    fake.expire(&page(), &toast_id);
    assert!(fake.plugin().history.is_empty());
    assert!(world.fs.file(&rec.path).is_none());
}

#[test]
fn import_settings_and_profile_preview_errors_and_confirmations() {
    let world = World::new();
    world.fs.put("C:/Users/demo/bad.json", b"{not json");
    world.fs.put("C:/Users/demo/other.json", br#"{"app":"other","version":1,"keys":{}}"#);
    world.fs.put("C:/Users/demo/future.json", br#"{"app":"fuyu","version":9,"keys":{"fuyu-locale":"en"}}"#);
    world.fs.put("C:/Users/demo/empty.json", br#"{"app":"fuyu","version":1,"keys":{}}"#);
    world.fs.put("C:/Users/demo/legacy.json", LEGACY_BACKUP_SAMPLE.as_bytes());
    world.fs.put("C:/Users/demo/work.fuyu-profile", PROFILE_SAMPLE.as_bytes());
    let oversized = format!(r#"{{"format":"fuyu-profile","version":1,"pad":"{}"}}"#, "x".repeat(1_100_000));
    world.fs.put("C:/Users/demo/huge.fuyu-profile", oversized.as_bytes());

    let mut fake = world.fake().system("macos").start();
    fake.show(&page());
    switch_tab(&mut fake, "import");

    for (path, expected) in [
        ("C:/Users/demo/bad.json", "这个文件不是有效的 JSON，无法恢复。"),
        ("C:/Users/demo/other.json", "这不是浮屿导出的设置文件。"),
        ("C:/Users/demo/future.json", "这个设置文件来自更新的版本，请先把浮屿更新到最新版。"),
        ("C:/Users/demo/empty.json", "这个文件里没有可以恢复的设置。"),
        ("C:/Users/demo/huge.fuyu-profile", "配置包超过 1 MB，无法读取。"),
    ] {
        fake.fill(&page(), "pick", path);
        assert!(fake.texts(&page()).iter().any(|t| t == expected), "{path}: {:?}", fake.texts(&page()));
    }

    fake.fill(&page(), "pick", "C:/Users/demo/legacy.json");
    assert!(fake.texts(&page()).iter().any(|t| t.contains("旧版格式")));
    fake.click(&page(), "确认请求恢复");
    assert_eq!(fake.asking(&page()), ["用这个文件里的设置替换当前设置？"]);
    fake.click(&page(), "用这个文件里的设置替换当前设置？");
    assert!(fake.texts(&page()).iter().any(|t| t.contains("现在的设置没有改动")));

    fake.fill(&page(), "pick", "C:/Users/demo/work.fuyu-profile");
    let texts = fake.texts(&page());
    assert!(texts.iter().any(|t| t.contains("来自 work.fuyu-profile")));
    assert!(texts.iter().any(|t| t.contains("跳过") && t.contains("快捷键")));
    assert!(texts.iter().any(|t| t.contains("带了签名")));
    fake.click(&page(), "请求应用配置包");
    fake.click(&page(), "确定按上面的计划请求应用配置包？");
    assert!(fake.texts(&page()).iter().any(|t| t.contains("什么都没有改动")));
}

#[test]
fn snapshots_tab_lists_verifies_large_files_with_pace_and_detects_tampering() {
    let world = World::new();
    let ls_bytes = br#"{"fuyu-locale":"zh-CN"}"#;
    let large_todo = format!(r#"{{"version":2,"pad":"{}"}}"#, "a".repeat(300_000));
    let snap_dir = "C:/Users/demo/.fuyu/backups/pre-update-0.4.1-20270115";
    let manifest = json!({
        "version": 1,
        "fromVersion": "0.4.1",
        "toVersion": "sync",
        "createdAt": 1_800_000_000_000i64,
        "localStorage": { "path": "local-storage.json", "size": ls_bytes.len(), "sha256": sha256_hex(ls_bytes) },
        "files": [{ "path": "todos.json", "size": large_todo.len(), "sha256": sha256_hex(large_todo.as_bytes()) }],
        "skipped": []
    });
    world.fs.put(&format!("{snap_dir}/manifest.json"), manifest.to_string().as_bytes());
    world.fs.put(&format!("{snap_dir}/local-storage.json"), ls_bytes);
    world.fs.put(&format!("{snap_dir}/files/todos.json"), large_todo.as_bytes());

    let mut fake = world.fake().start();
    fake.show(&page());
    switch_tab(&mut fake, "snapshots");
    assert_eq!(fake.rows(&page(), SNAPSHOT_LIST, 0, 10).len(), 1);
    assert!(fake.row_texts(&page(), SNAPSHOT_LIST, 0, 1).iter().any(|t| t.contains("第一次同步前")));

    fake.click(&page(), "校验完整性");
    assert!(fake.texts(&page()).iter().any(|t| t.contains("校验通过")));
    assert!(world.timer.waits().len() >= 2);

    world.fs.put(&format!("{snap_dir}/files/todos.json"), b"tampered");
    fake.click(&page(), "校验完整性");
    assert!(fake.texts(&page()).iter().any(|t| t.contains("校验失败")));

    assert!(fake.texts(&page()).iter().any(|t| t.contains("新版恢复不了旧版的备份")));
}

#[test]
fn the_backups_of_the_app_are_listed_made_and_put_back() {
    let world = World::new();
    let mut fake = world.fake().start();
    fake.show(&page());
    switch_tab(&mut fake, "snapshots");
    let says = |fake: &mut Fake<Backup>, what: &str| fake.texts(&page()).iter().any(|text| text.contains(what));
    assert!(says(&mut fake, "还没有备份") && !says(&mut fake, "旧版浮屿"));

    fake.click(&page(), "现在备份");
    assert!(says(&mut fake, "备份好了"));
    assert_eq!(fake.rows(&page(), KEPT_LIST, 0, 10).len(), 1);
    assert!(fake.row_texts(&page(), KEPT_LIST, 0, 1).iter().any(|text| text.contains("手动备份")));

    world.backups.set_says_no(true);
    fake.click(&page(), "恢复…");
    assert!(world.backups.restored().is_empty() && !says(&mut fake, "正在关掉重开"));
    world.backups.set_says_no(false);
    fake.click(&page(), "恢复…");
    assert_eq!(world.backups.restored(), ["asked-1"]);
    assert!(says(&mut fake, "正在关掉重开"));

    world.backups.set_refusal(Some(Failure::new("no-room", "the disk is 5 bytes short")));
    fake.click(&page(), "现在备份");
    assert!(says(&mut fake, "磁盘空间不够") && !says(&mut fake, "bytes short"));
}

#[test]
fn large_settings_file_reads_in_chunks_with_pace_and_persists_state_across_restart() {
    let world = World::new();
    let big_value = "x".repeat(3_500_000);
    let big_backup = json!({
        "app": "fuyu",
        "version": 1,
        "exportedAt": "2027-01-15T08:00:00Z",
        "keys": {
            "fuyu-settings": big_value,
            "fuyu-locale": "zh-CN"
        }
    })
    .to_string();
    world.fs.put("C:/Users/demo/big-settings.json", big_backup.as_bytes());

    let mut fake = world.fake().start();
    fake.show(&page());
    switch_tab(&mut fake, "import");
    fake.fill(&page(), "pick", "C:/Users/demo/big-settings.json");
    assert!(fake.texts(&page()).iter().any(|t| t.contains("包含 2 组设置")));
    assert!(world.timer.waits().len() >= 20);

    switch_tab(&mut fake, "export");
    fake.command("export-settings");
    let saved = fake.stop();
    let restarted = world.fake().state(saved).start();
    assert_eq!(restarted.plugin().history.len(), 1);
}

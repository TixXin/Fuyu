mod support;

use std::collections::BTreeMap;

use external_storage::model::PromptAnswer;
use external_storage::page::{BANNER_ID, LIST_ID, TRAIL_ID};
use external_storage::{
    Act, ExternalStorage, IDLE_STOP_TIMER, PROMPT_TIMEOUT_TIMER, RETRY_TIMER, SETTLE_TIMER, SNOOZE_PREFIX,
};
use fuyu_plugin::api::{Contract, Failure, Inbound, UserAct};
use fuyu_plugin::fake::{LOCALES, assert_texts};
use fuyu_plugin::view::{Action, Node, Tone, check};
use fuyu_plugin::{Closed, Frame, Plugin, Point, Surface};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_data::fs::{Changed, FsV1};
use fuyu_system_machine::process::{Output, ProcessV1};
use fuyu_system_machine::volumes::{Volume, VolumesV1};
use serde_json::json;
use support::{World, mac_plist, page, row_titles, says, win_drive};

fn due(id: &str) -> Due {
    Due { id: id.to_owned(), seq: 1, due_ms: 0, fired_ms: 0, missed: false }
}

fn banner_surface() -> Surface {
    Surface::new(Point::Banner, BANNER_ID)
}

fn trail_surface() -> Surface {
    Surface::new(Point::Collapsed, TRAIL_ID)
}

#[test]
fn shared_audit_passes_across_locales_states_and_narrow_windows() {
    assert_texts(ExternalStorage::TEXT);

    for locale in LOCALES {
        let empty_world = World::default();
        empty_world.plug(&[]);
        let mut empty_app = empty_world.fake().locale(locale).start();
        empty_app.show(&page());
        empty_app.audit(&page());

        let loading_world = World::default();
        let mut loading_app = loading_world.fake_without_volumes().locale(locale).start();
        loading_app.show(&page());
        loading_app.audit(&page());
        let call = loading_app.calls().iter().find(|c| c.service == VolumesV1::NAME).unwrap().id;
        loading_app.fail(call, Failure::TIMEOUT, "slow");
        loading_app.audit(&page());

        let world = World::default();
        world.plug(&[
            win_drive("E", "BackupUSB", "A1", 64_000_000_000, 40_000_000_000),
            win_drive("F", "CameraSD", "B2", 128_000_000_000, 80_000_000_000),
        ]);
        world.fs.put_dir("E:/Projects/2026/Reports/Q4");
        world.fs.put_file("E:/Projects/2026/Reports/Q4/summary.pdf", b"pdf");
        world.fs.put_file("E:/Projects/2026/Reports/Q4/photo.png", b"png");

        let mut app = world.fake().locale(locale).setting("showOnBar", true).start();
        app.show(&page());
        app.act(
            &page(),
            UserAct {
                action: Action::of(&Act::Navigate("E:/Projects/2026/Reports/Q4".into())),
                ..UserAct::default()
            },
        );
        app.audit(&page());
        app.audit(&trail_surface());

        let cut_label = if locale == "en" { "Cut" } else { "剪切" };
        let delete_label = if locale == "en" { "Delete" } else { "删除" };
        app.pick_row(&page(), LIST_ID, &["E:/Projects/2026/Reports/Q4/summary.pdf"], cut_label);
        app.pick_row(&page(), LIST_ID, &["E:/Projects/2026/Reports/Q4/photo.png"], delete_label);
        app.audit(&page());

        world.plug(&[
            win_drive("E", "BackupUSB", "A1", 64_000_000_000, 40_000_000_000),
            win_drive("F", "CameraSD", "B2", 128_000_000_000, 80_000_000_000),
            win_drive("G", "NewDrive", "C3", 16_000_000_000, 8_000_000_000),
        ]);
        world.fs.put_file("G:/readme.txt", b"hi");
        app.emit(VolumesV1::changed(), &());
        app.audit(&page());
        app.audit(&banner_surface());

        app.send(Inbound::Render {
            id: 9001,
            surface: page(),
            frame: Frame { width: 320, height: 360, dark: true },
        });
        let tree = app.plugin().view(&page(), &fuyu_plugin::Env::default());
        assert!(check(&tree).is_ok());
    }
}

#[test]
fn initial_scan_loading_failure_retry_and_preserving_existing_drives() {
    let world = World::default();
    let mut loading = world.fake_without_volumes().start();
    loading.show(&page());
    says(&mut loading, "正在查找外部存储");

    let call = loading.calls().iter().find(|c| c.service == VolumesV1::NAME).unwrap().id;
    loading.fail(call, Failure::TIMEOUT, "slow");
    says(&mut loading, "无法读取外部存储");
    assert!(world.timer.set_ids().contains(&RETRY_TIMER.to_owned()));

    loading.emit(TimerV1::due(), &due(RETRY_TIMER));
    let retry_call = loading.calls().iter().find(|c| c.service == VolumesV1::NAME).unwrap().id;
    let payload = [win_drive("E", "Later", "S1", 100, 50)];
    world.fs.put_file("E:/hello.txt", b"hi");
    loading.reply(retry_call, &payload);
    assert_eq!(loading.plugin().drives.len(), 1);
    assert!(loading.banner(BANNER_ID).is_none());

    loading.click(&page(), "刷新");
    let fail_call = loading.calls().iter().find(|c| c.service == VolumesV1::NAME).unwrap().id;
    loading.fail(fail_call, Failure::TIMEOUT, "slow");
    assert_eq!(loading.plugin().drives.len(), 1);
}

#[test]
fn a_change_during_a_scan_leads_to_one_more_scan() {
    let world = World::default();
    let mut fake = world.fake_without_volumes().start();
    let first = fake.calls().iter().find(|c| c.service == VolumesV1::NAME).unwrap().id;
    fake.reply(first, &Vec::<Volume>::new());

    fake.click(&page(), "刷新");
    let second = fake.calls().iter().find(|c| c.service == VolumesV1::NAME).unwrap().id;
    assert!(!fake.plugin().scan_again);
    fake.emit(VolumesV1::changed(), &());
    fake.command("refresh");
    assert!(fake.plugin().scan_again);

    fake.reply(second, &Vec::<Volume>::new());
    assert_eq!(fake.calls().iter().filter(|c| c.service == VolumesV1::NAME).count(), 1);
}

#[test]
fn watching_stops_after_fifteen_seconds_and_a_mac_asks_diskutil_only_when_told() {
    let world = World::default();
    world.plug(&[]);
    let mut fake = world.fake().setting("promptOnInsert", false).start();
    assert!(!fake.plugin().watching);
    fake.show(&page());
    assert!(fake.plugin().watching);
    fake.hide(&page());
    assert!(fake.plugin().idle_stop_armed);
    assert!(world.timer.set_ids().contains(&IDLE_STOP_TIMER.to_owned()));
    fake.emit(TimerV1::due(), &due(IDLE_STOP_TIMER));
    assert!(!fake.plugin().watching);

    let mac_world = World::default();
    mac_world.fs.put_dir("/Volumes/USB");
    mac_world.process.set_mac_plist(
        "/Volumes/USB",
        Output {
            code: Some(0),
            stdout: mac_plist("USB", "/Volumes/USB", "U1", 1000, 500),
            stderr: String::new(),
            truncated: false,
        },
    );
    let mut mac = mac_world.fake().system("macos").start();
    assert_eq!(mac.plugin().drives.len(), 1);
    mac_world.process.clear_runs();
    mac.pass(60_000);
    assert!(mac_world.process.runs().is_empty());
    assert!(mac_world.timer.set_ids().is_empty());
    mac_world.fs.put_dir("/Volumes/SD");
    mac_world.process.set_mac_plist(
        "/Volumes/SD",
        Output {
            code: Some(0),
            stdout: mac_plist("SD", "/Volumes/SD", "U2", 2000, 1000),
            stderr: String::new(),
            truncated: false,
        },
    );
    let mounted = Changed { path: "/Volumes".to_owned(), changes: Vec::new(), gone: false };
    mac.emit(FsV1::changed(), &mounted);
    assert_eq!(mac.plugin().drives.len(), 2);
    assert!(mac_world.timer.set_ids().contains(&SETTLE_TIMER.to_owned()));
    assert_eq!(mac_world.volumes.asked(), 0);
}

#[test]
fn behind_a_closed_page_it_only_waits_to_be_told_and_never_reads_a_folder() {
    let world = World::default();
    world.plug(&[win_drive("E", "Old", "A1", 100, 50)]);
    world.fs.put_file("E:/a.txt", b"a");
    let mut fake = world.fake().start();
    assert_eq!((world.volumes.asked(), fake.plugin().drives.len()), (1, 1));
    assert!(world.timer.set_ids().is_empty());
    fake.pass(600_000);
    assert_eq!(world.volumes.asked(), 1);

    fake.emit(VolumesV1::changed(), &());
    assert_eq!(world.volumes.asked(), 2);
    world.plug(&[win_drive("E", "Old", "A1", 100, 50), win_drive("F", "Slow", "B2", 100, 50)]);
    fake.emit(TimerV1::due(), &due(SETTLE_TIMER));
    assert_eq!(world.volumes.asked(), 3);
    assert_eq!(fake.plugin().prompts.pending().unwrap().drive_id, "win:F:B2");
    assert!(fake.plugin().entries.is_empty());
    assert!(world.process.runs().is_empty());

    fake.show(&page());
    assert_eq!(row_titles(&mut fake), ["a.txt"]);
    assert!(world.process.runs().is_empty());
}

#[test]
fn a_drive_plugged_in_while_it_rested_is_asked_about_and_the_ones_before_are_not() {
    let world = World::default();
    let old = win_drive("E", "Old", "A1", 100, 50);
    world.plug(std::slice::from_ref(&old));
    world.fs.put_file("E:/Docs/a.txt", b"a");
    let mut fake = world.fake().start();
    fake.show(&page());
    fake.tap(&page(), "E:/Docs");
    fake.pick_row(&page(), LIST_ID, &["E:/Docs/a.txt"], "剪切");
    fake.hide(&page());
    let kept = fake.in_memory().cloned().unwrap();
    let saved = fake.stop();

    let new = win_drive("F", "New", "B2", 100, 50);
    world.plug(&[old.clone(), new.clone()]);
    let mut woken = world.fake().state(saved.clone()).memory(kept).start();
    assert_eq!(woken.plugin().prompts.pending().unwrap().drive_id, "win:F:B2");
    woken.show(&page());
    assert_eq!(woken.plugin().current_path, "E:/Docs");
    assert_eq!(woken.plugin().clipboard.as_ref().unwrap().path, "E:/Docs/a.txt");

    woken.click(&banner_surface(), "稍候提醒");
    woken.pass(5 * 60_000);
    let (kept, now) = (woken.in_memory().cloned().unwrap(), woken.now());
    let mut late = world.fake_without_volumes().state(saved.clone()).memory(kept).at(now).start();
    late.emit(TimerV1::due(), &due(&format!("{SNOOZE_PREFIX}win:F:B2")));
    assert!(late.banner(BANNER_ID).is_none());
    let call = late.calls().iter().find(|c| c.service == VolumesV1::NAME).unwrap().id;
    late.reply(call, &[old, new]);
    assert!(late.banner(BANNER_ID).unwrap().title.contains("New"));

    let fresh = world.fake().state(saved).start();
    assert!(fresh.plugin().prompts.pending().is_none());
}

#[test]
fn insert_prompt_queue_snooze_timeout_and_stale_banner_guard() {
    let world = World::default();
    world.plug(&[]);
    let mut fake = world.fake().start();
    fake.show(&page());

    let d1 = win_drive("E", "Part A", "A1", 100, 50);
    let d2 = win_drive("F", "Part B", "B2", 200, 100);
    world.fs.put_file("E:/a.txt", b"a");
    world.fs.put_file("F:/b.txt", b"b");
    world.plug(&[d1.clone(), d2.clone()]);
    fake.emit(VolumesV1::changed(), &());

    assert_eq!(fake.plugin().prompts.pending().unwrap().drive_id, "win:E:A1");
    assert!(fake.banner(BANNER_ID).unwrap().title.contains("Part A"));

    fake.act(
        &banner_surface(),
        UserAct {
            action: Action::of(&Act::PromptAnswer {
                drive_id: "win:Z:STALE".to_owned(),
                answer: PromptAnswer::Yes,
            }),
            ..UserAct::default()
        },
    );
    assert_eq!(fake.plugin().prompts.pending().unwrap().drive_id, "win:E:A1");

    fake.click(&banner_surface(), "是");
    assert_eq!(fake.plugin().active_drive_id, "win:E:A1");
    assert_eq!(world.island.asked(), [Some("main".to_owned())]);
    assert_eq!(fake.plugin().prompts.pending().unwrap().drive_id, "win:F:B2");

    fake.click(&banner_surface(), "稍候提醒");
    assert!(fake.banner(BANNER_ID).is_none());
    let snooze_id = format!("{SNOOZE_PREFIX}win:F:B2");
    assert!(world.timer.set_ids().contains(&snooze_id));
    fake.pass(5 * 60_000);
    fake.emit(TimerV1::due(), &due(&snooze_id));
    assert_eq!(fake.plugin().prompts.pending().unwrap().drive_id, "win:F:B2");

    let d3 = win_drive("G", "Part C", "C3", 300, 150);
    world.fs.put_file("G:/c.txt", b"c");
    world.plug(&[d1, d2, d3]);
    fake.emit(VolumesV1::changed(), &());
    fake.close_banner(BANNER_ID, Closed::Expired);
    assert_eq!(fake.plugin().prompts.pending().unwrap().drive_id, "win:G:C3");

    fake.emit(TimerV1::due(), &due(PROMPT_TIMEOUT_TIMER));
    assert!(fake.plugin().prompts.pending().is_none());
}

#[test]
fn eject_outcomes_mutual_exclusion_and_no_double_eject() {
    let world = World::default();
    world.plug(&[win_drive("E", "Backup", "A1", 100, 50)]);
    world.fs.put_file("E:/doc.txt", b"hi");
    world.process.set_eject(Output { code: Some(2), stdout: "BUSY".into(), stderr: String::new(), truncated: false });

    let mut fake = world.fake().start();
    fake.show(&page());
    fake.click(&page(), "安全弹出");
    says(&mut fake, "仍有文件正在被占用");

    world.process.set_eject(Output { code: Some(1), stdout: String::new(), stderr: "err".into(), truncated: false });
    fake.click(&page(), "安全弹出");
    says(&mut fake, "弹出「Backup」失败");

    world.process.set_eject(Output { code: Some(0), stdout: "OK".into(), stderr: String::new(), truncated: false });
    world.plug(&[]);
    fake.click(&page(), "安全弹出");
    says(&mut fake, "已安全弹出「Backup」");
    assert!(fake.plugin().drives.is_empty());

    let slow_world = World::default();
    slow_world.fs.put_file("E:/doc.txt", b"hi");
    let mut slow = slow_world.fake_without_answers().start();
    slow.show(&page());
    let scan_id = slow.calls().iter().find(|c| c.service == VolumesV1::NAME).unwrap().id;
    let payload = [win_drive("E", "Slow", "A1", 100, 50)];
    slow.reply(scan_id, &payload);
    slow.click(&page(), "安全弹出");
    assert_eq!(slow.plugin().ejecting_drive_id.as_deref(), Some("win:E:A1"));
    slow.act(&page(), UserAct { action: Action::of(&Act::Eject("win:E:A1".into())), ..UserAct::default() });
    let eject_calls = slow.calls().iter().filter(|c| c.service == ProcessV1::NAME).count();
    assert_eq!(eject_calls, 1);
    slow.act(&page(), UserAct { action: Action::of(&Act::Paste), ..UserAct::default() });
    says(&mut slow, "当前有操作正在进行");
}

#[test]
fn drive_swap_invalidates_clipboard_and_confirm_delete_and_blocks_mutations() {
    let world = World::default();
    world.plug(&[win_drive("E", "OldUSB", "OLD1", 100, 50)]);
    world.fs.put_file("E:/report.txt", b"report");
    world.fs.put_dir("E:/Docs");

    let mut fake = world.fake().start();
    fake.show(&page());
    fake.pick_row(&page(), LIST_ID, &["E:/report.txt"], "剪切");
    assert_eq!(fake.plugin().clipboard.as_ref().unwrap().drive_id, "win:E:OLD1");
    fake.pick_row(&page(), LIST_ID, &["E:/report.txt"], "删除");
    assert!(fake.plugin().pending_delete.is_some());

    world.plug(&[win_drive("E", "NewUSB", "NEW2", 100, 50)]);
    fake.click(&page(), "刷新");
    assert!(fake.plugin().clipboard.is_none());
    assert!(fake.plugin().pending_delete.is_none());

    world.plug(&[win_drive("E", "SwappedAgain", "SWAP3", 100, 50)]);
    fake.pick_row(&page(), LIST_ID, &["E:/report.txt"], "删除");
    fake.click(&page(), "确认删除");
    says(&mut fake, "这块盘刚才换过或拔掉了");
    assert!(world.fs.has_entry("E:/report.txt"));

    world.plug(&[win_drive("E", "AndAgain", "SWAP4", 100, 50)]);
    fake.rename(&page(), LIST_ID, "E:/report.txt", "changed.txt");
    says(&mut fake, "这块盘刚才换过或拔掉了");
    assert!(world.fs.has_entry("E:/report.txt"));
}

#[test]
fn file_actions_confirm_delete_cross_drive_refusal_open_reveal_shelf_drag_and_legacy_import() {
    let world = World::default();
    world.legacy.set_home("C:/Users/me/.fuyu");
    world.fs.put_file(
        "C:/Users/me/.fuyu/plugins-v3/data/@fuyu/external-storage/config.json",
        br#"{"showOnBar":true,"snoozeMinutes":10,"sortBy":"size"}"#,
    );
    world.plug(&[
        win_drive("E", "Work", "W1", 1000, 500),
        win_drive("F", "Other", "O2", 1000, 500),
    ]);
    world.fs.put_file("E:/R&D, 100%.txt", b"notes");
    world.fs.put_file("E:/tool.exe", b"mz");
    world.fs.put_dir("E:/Folder");
    world.fs.put_dir("F:/Inbox");
    world.shell.refuse(&[".exe"]);

    let mut fake = world.fake().start();
    fake.show(&page());
    assert!(fake.plugin().legacy_imported);
    assert_eq!(world.legacy.carried()["snoozeMinutes"], json!(10));
    assert_eq!(world.legacy.carried()["sortBy"], json!("size"));

    let rows = fake.rows(&page(), LIST_ID, 0, 10);
    assert_eq!(rows.iter().find(|r| r.id == "E:/R&D, 100%.txt").unwrap().files, ["E:/R&D, 100%.txt"]);

    fake.tap(&page(), "E:/R&D, 100%.txt");
    assert_eq!(world.shell.opened(), ["E:/R&D, 100%.txt"]);

    fake.tap(&page(), "E:/tool.exe");
    says(&mut fake, "程序不能直接从外部存储打开");

    fake.pick_row(&page(), LIST_ID, &["E:/R&D, 100%.txt"], "在文件夹中显示");
    assert_eq!(world.shell.revealed(), [["E:/R&D, 100%.txt"]]);

    fake.pick_row(&page(), LIST_ID, &["E:/R&D, 100%.txt"], "加入文件中转");
    assert_eq!(world.shelf.added(), [["E:/R&D, 100%.txt"]]);
    says(&mut fake, "加入文件中转");

    world.shelf.set_unavailable(true);
    fake.pick_row(&page(), LIST_ID, &["E:/R&D, 100%.txt"], "加入文件中转");
    says(&mut fake, "当前未开启文件中转服务");

    fake.pick_row(&page(), LIST_ID, &["E:/R&D, 100%.txt"], "剪切");
    let cut_row = fake.rows(&page(), LIST_ID, 0, 10).into_iter().find(|r| r.id == "E:/R&D, 100%.txt").unwrap();
    assert_eq!(cut_row.title[0].tone, Tone::Dim);

    fake.act(&page(), UserAct { action: Action::of(&Act::SelectDrive), value: Some("win:F:O2".into()), ..UserAct::default() });
    fake.click(&page(), "移动到此处");
    says(&mut fake, "还不能直接移到另一个盘");
    assert!(world.fs.has_entry("E:/R&D, 100%.txt"));

    fake.act(&page(), UserAct { action: Action::of(&Act::SelectDrive), value: Some("win:E:W1".into()), ..UserAct::default() });
    fake.tap(&page(), "E:/Folder");
    assert_eq!(fake.plugin().current_path, "E:/Folder");
    fake.click(&page(), "移动到此处");
    assert!(world.fs.has_entry("E:/Folder/R&D, 100%.txt"));
    assert!(fake.plugin().clipboard.is_none());

    fake.click(&page(), "返回上级");
    assert_eq!(fake.plugin().current_path, "E:/");

    fake.pick_row(&page(), LIST_ID, &["E:/tool.exe"], "删除");
    says(&mut fake, "确定永久删除");
    fake.click(&page(), "取消");
    assert!(world.fs.has_entry("E:/tool.exe"));

    fake.change_settings(BTreeMap::from([("confirmDelete".to_owned(), json!(false))]));
    fake.pick_row(&page(), LIST_ID, &["E:/tool.exe"], "删除");
    assert!(!world.fs.has_entry("E:/tool.exe"));

    fake.click(&page(), "外部存储设置");
    assert_eq!(world.island.settings_asked(), [""]);

    let tree = fake.render(&page());
    assert!(matches!(tree, Node::Stack(_)));
}

#[test]
fn large_five_thousand_entry_folder_pages_cleanly_and_shows_truncation_notice() {
    let world = World::default();
    world.plug(&[win_drive("E", "BigUSB", "BIG1", 64_000, 32_000)]);
    for i in 0..5_000 {
        world.fs.put_file(&format!("E:/file_{i:05}.txt"), b"x");
    }
    world.fs.mark_truncated("E:/");
    let mut fake = world.fake().start();
    fake.show(&page());
    says(&mut fake, "仅显示前 10000 项");
    let first_page = fake.rows(&page(), LIST_ID, 0, 60);
    let second_page = fake.rows(&page(), LIST_ID, 60, 120);
    let tail_page = fake.rows(&page(), LIST_ID, 4_980, 5_000);
    assert_eq!((first_page.len(), second_page.len(), tail_page.len()), (60, 60, 20));
    assert_eq!(row_titles(&mut fake).len(), 60);
    fake.audit(&page());
}

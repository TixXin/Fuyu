mod world;

use std::collections::BTreeMap;

use fuyu_plugin::Failure;
use fuyu_plugin::api::{Caller, Frame};
use fuyu_plugin::view::Tone;
use fuyu_system_machine::power::{PowerV1, Source};
use serde_json::Value;
use fuyu_system_machine::sysinfo::{BatteryInfo, DisplaysAwake, ProgramUse, SysinfoV1};
use system_monitor::monitor::SystemMonitorV1;
use system_monitor::{PROGRAMS_LIST_ID, SAMPLE_TIMER, SETTLE_TIMER, WIDGET_APPS_LIST_ID};
use world::{
    FIXED_NOW_MS, World, bar, choose_option, fire_settle, network_widget, page, render_at_frame, shows,
    status_widget, tick,
};

#[test]
fn starts_idle_with_zero_timers_until_a_surface_or_background_history_needs_data() {
    let world = World::windows();
    let fake = world.fake().start();
    assert!(world.timer.set_ids().is_empty());
    assert!(world.sysinfo.base_calls().is_empty());
    assert_eq!(
        fake.serves(),
        [system_monitor::monitor::MONITOR_SERVICE.to_owned()]
    );
}

#[test]
fn page_open_samples_at_1s_2s_3s_10s_and_reads_disk_only_for_visible_bar() {
    let world = World::windows();
    let mut fake = world.fake().start();

    fake.show(&page());
    assert_eq!(world.timer.set_for(SAMPLE_TIMER), Some(1_000));
    assert_eq!(world.sysinfo.base_calls().len(), 1);
    assert_eq!(world.sysinfo.gpu_calls().len(), 1);
    assert!(world.sysinfo.gpu_calls()[0].detail);
    assert_eq!(world.sysinfo.program_calls(), 1);
    assert_eq!(world.sysinfo.battery_calls(), 1);
    assert_eq!(world.sysinfo.disk_calls(), 0);

    tick(&mut fake, 1_000);
    assert_eq!(world.sysinfo.base_calls().len(), 2);
    assert_eq!(world.sysinfo.gpu_calls().len(), 1);
    assert_eq!(world.sysinfo.program_calls(), 1);
    assert_eq!(world.sysinfo.battery_calls(), 1);

    tick(&mut fake, 1_000);
    assert_eq!(world.sysinfo.base_calls().len(), 3);
    assert_eq!(world.sysinfo.gpu_calls().len(), 2);
    assert_eq!(world.sysinfo.program_calls(), 1);

    tick(&mut fake, 1_000);
    assert_eq!(world.sysinfo.program_calls(), 2);

    for _ in 0..7 {
        tick(&mut fake, 1_000);
    }
    assert_eq!(world.sysinfo.battery_calls(), 2);
    assert_eq!(world.sysinfo.disk_calls(), 0);

    fake.change_settings(BTreeMap::from([("barDisk".to_owned(), Value::Bool(true))]));
    tick(&mut fake, 1_000);
    assert_eq!(world.sysinfo.disk_calls(), 0);

    fake.show(&bar());
    tick(&mut fake, 1_000);
    assert_eq!(world.sysinfo.disk_calls(), 1);

    for _ in 0..10 {
        tick(&mut fake, 1_000);
    }
    assert_eq!(world.sysinfo.disk_calls(), 1);

    for _ in 0..20 {
        tick(&mut fake, 1_000);
    }
    assert_eq!(world.sysinfo.disk_calls(), 2);
}

#[test]
fn closing_page_keeps_five_minute_curves_and_immediately_refreshes_gpu() {
    let world = World::macos();
    let mut fake = world.fake().start();

    fake.show(&bar());
    fake.show(&page());
    tick(&mut fake, 1_000);
    let points_while_open = fake.plugin().history.len();
    assert!(points_while_open >= 2);
    let gpu_before_close = world.sysinfo.gpu_calls().len();

    fake.pass(500);
    fake.hide(&page());
    assert!(fake.plugin().history.len() >= points_while_open);
    assert_eq!(
        world.sysinfo.gpu_calls().len(),
        gpu_before_close + 1,
        "closing the monitor page must immediately refresh GPU once so the curve has no gap"
    );
    assert!(!world.sysinfo.gpu_calls().last().expect("gpu req").detail);

    tick(&mut fake, 5_000);
    assert!(fake.plugin().history.len() > points_while_open);
}

#[test]
fn collapsed_bar_stops_when_hidden_skips_unshown_memory_and_settles_network_after_600ms() {
    let world = World::windows();
    let mut fake = world
        .fake()
        .setting("barMemory", false)
        .setting("barNetwork", true)
        .setting("intervalMs", 2_000)
        .start();

    fake.show(&bar());
    assert_eq!(world.timer.set_for(SAMPLE_TIMER), Some(2_000));
    assert_eq!(world.sysinfo.base_calls().len(), 1);
    assert!(!world.sysinfo.base_calls()[0].memory);
    assert!(world.sysinfo.base_calls()[0].network);

    tick(&mut fake, 2_000);
    assert!(!world.sysinfo.base_calls().last().expect("base").memory);
    let trail_initial = fake.trail("bar").expect("trail on bar");
    assert!(trail_initial.text.contains("↓2.3M ↑313K"), "{}", trail_initial.text);

    fake.hide(&bar());
    assert!(
        !world.timer.set_ids().contains(&SAMPLE_TIMER.to_owned()),
        "timers must stop when bar is hidden"
    );

    world.sysinfo.set_network(9_600_000, 1_048_576);
    fake.pass(15_000);
    fake.show(&bar());

    let trail_held = fake.trail("bar").expect("held trail");
    assert!(
        trail_held.text.contains("↓2.3M ↑313K"),
        "expected held previous network rate immediately on return, got {}",
        trail_held.text
    );
    assert_eq!(world.timer.set_for(SETTLE_TIMER), Some(600));

    fire_settle(&mut fake, 600);
    let trail_settled = fake.trail("bar").expect("settled trail");
    assert!(
        trail_settled.text.contains("↓9.2M ↑1.0M"),
        "expected refreshed network rate after 600ms settle, got {}",
        trail_settled.text
    );
}

#[test]
fn sleep_wake_displays_awake_and_power_source_control_sampling() {
    let world = World::windows();
    let mut fake = world
        .fake()
        .setting("barNetwork", true)
        .setting("barBattery", true)
        .start();

    fake.show(&bar());
    tick(&mut fake, 2_000);
    assert!(world.timer.set_ids().contains(&SAMPLE_TIMER.to_owned()));

    fake.emit(SysinfoV1::displays_awake(), &DisplaysAwake::new(false));
    assert!(!world.timer.set_ids().contains(&SAMPLE_TIMER.to_owned()));

    world.sysinfo.set_network(5_242_880, 524_288);
    fake.pass(10_000);
    fake.emit(SysinfoV1::displays_awake(), &DisplaysAwake::new(true));
    assert!(world.timer.set_ids().contains(&SAMPLE_TIMER.to_owned()));
    assert_eq!(world.timer.set_for(SETTLE_TIMER), Some(600));
    fire_settle(&mut fake, 600);
    assert!(fake.trail("bar").expect("trail").text.contains("↓5.0M"));

    fake.emit(PowerV1::sleep(), &());
    assert!(world.timer.set_ids().is_empty());

    world.sysinfo.set_cpu(93.0);
    fake.pass(30_000);
    fake.emit(PowerV1::wake(), &());
    assert!(world.timer.set_ids().contains(&SAMPLE_TIMER.to_owned()));
    let hot_trail = fake.trail("bar").expect("trail after wake");
    assert_eq!(hot_trail.tone, Tone::Danger);

    let bat_before = world.sysinfo.battery_calls();
    world.sysinfo.set_battery(Some(BatteryInfo::new().with_percent(15.0).with_charging(false).with_plugged_in(false)));
    fake.emit(PowerV1::source(), &Source::new(true));
    assert_eq!(world.sysinfo.battery_calls(), bat_before + 1);
    assert_eq!(fake.trail("bar").expect("battery warn").tone, Tone::Danger);

    world.sysinfo.set_cpu(20.0);
    tick(&mut fake, 2_000);
    assert_eq!(fake.trail("bar").expect("battery 15% warm").tone, Tone::Warn);
}

#[test]
fn windows_background_history_and_macos_background_cadences_match_spec() {
    let win = World::windows();
    let mut win_fake = win.fake().setting("backgroundHistory", true).start();
    assert_eq!(win.timer.set_for(SAMPLE_TIMER), Some(5_000));
    assert_eq!(win.sysinfo.base_calls().len(), 1);
    assert!(win.sysinfo.base_calls()[0].network);
    assert_eq!(win.sysinfo.gpu_calls().len(), 1);

    win_fake.emit(SysinfoV1::displays_awake(), &DisplaysAwake::new(false));
    assert_eq!(
        win.timer.set_for(SAMPLE_TIMER),
        Some(5_000),
        "Windows backgroundHistory continues recording at 5s while displays are off"
    );
    tick(&mut win_fake, 5_000);
    assert_eq!(win.sysinfo.gpu_calls().len(), 2);

    let mac = World::macos();
    let mut mac_fake = mac.fake().system("macos").setting("showOnBar", false).start();
    assert!(mac.timer.set_ids().is_empty());

    mac_fake.show(&bar());
    assert_eq!(mac.timer.set_for(SAMPLE_TIMER), Some(5_000));
    tick(&mut mac_fake, 5_000);
    let gpu_at_5s = mac.sysinfo.gpu_calls().len();
    assert_eq!(gpu_at_5s, 1);
    tick(&mut mac_fake, 5_000);
    assert_eq!(mac.sysinfo.gpu_calls().len(), gpu_at_5s);
    tick(&mut mac_fake, 5_000);
    assert_eq!(mac.sysinfo.gpu_calls().len(), gpu_at_5s);
    tick(&mut mac_fake, 5_000);
    assert_eq!(mac.sysinfo.gpu_calls().len(), gpu_at_5s + 1);
}

#[test]
fn windows_program_icons_limit_concurrency_evict_lru_and_release_blobs_on_stop() {
    let world = World::windows();
    let first_batch: Vec<ProgramUse> = (0..10)
        .map(|i| ProgramUse::new()
            .with_name(format!("AppA{i:02}.exe"))
            .with_count(1)
            .with_cpu_percent((30 - i) as f64)
            .with_memory_bytes((100 + i as u64) * 1024 * 1024)
            .with_path(Some(format!("C:/Apps/AppA{i:02}.exe")))
            .with_is_self(false))
        .collect();
    world.sysinfo.set_programs(first_batch);

    let mut fake = world.fake().start();
    fake.show(&page());
    assert_eq!(world.painter.asked_paths().len(), 10);
    assert!(shows(&mut fake, &page(), "blob:1"));

    for batch in 1..=7_u32 {
        let entries: Vec<ProgramUse> = (0..10)
            .map(|i| ProgramUse::new()
                .with_name(format!("Batch{batch}App{i:02}.exe"))
                .with_count(1)
                .with_cpu_percent((40 - i) as f64)
                .with_memory_bytes((200 + i as u64) * 1024 * 1024)
                .with_path(Some(format!("C:/Apps/Batch{batch}App{i:02}.exe")))
                .with_is_self(false))
            .collect();
        world.sysinfo.set_programs(entries);
        tick(&mut fake, 3_000);
    }
    let evicted = world.painter.released().len();
    assert!(evicted > 0, "LRU cache over 64 icons must evict and release unseen blobs");

    fake.stop();
    assert!(
        world.painter.released().len() > evicted,
        "stopping the plugin must release all remaining cached icon blobs"
    );

    let mac_world = World::macos();
    let mut mac_fake = mac_world.fake().system("macos").start();
    mac_fake.show(&page());
    assert!(
        mac_world.painter.asked_paths().is_empty(),
        "macOS uses initial badges and does not fetch exe icons"
    );
}

#[test]
fn programs_sort_toggle_and_open_task_manager_or_activity_monitor() {
    let world = World::windows();
    let mut fake = world.fake().start();
    fake.show(&page());

    let cpu_rows = fake.row_texts(&page(), PROGRAMS_LIST_ID, 0, 10);
    assert_eq!(cpu_rows.first().map(String::as_str), Some("Code"));
    assert!(cpu_rows.iter().any(|t| t == "浮屿"));

    let rendered_json = serde_json::to_string(&fake.render(&page())).expect("json");
    assert!(!rendered_json.contains("释放内存"));
    assert!(!rendered_json.contains("结束进程"));

    choose_option(&mut fake, &page(), "程序排序", "memory");
    let mem_rows = fake.row_texts(&page(), PROGRAMS_LIST_ID, 0, 10);
    assert_eq!(mem_rows.first().map(String::as_str), Some("Browser"));

    fake.click(&page(), "打开任务管理器");
    assert_eq!(world.desk.launched(), ["C:/Windows/System32/Taskmgr.exe"]);

    world.desk.refuse_with("access denied");
    fake.click(&page(), "打开任务管理器");
    assert!(shows(&mut fake, &page(), "没能打开任务管理器：access denied"));
    fake.click(&page(), "关闭提示");
    assert!(!shows(&mut fake, &page(), "access denied"));

    fake.click(&page(), "监控设置");
    assert_eq!(world.island.settings_asked(), [""]);

    fake.command("open");
    assert_eq!(world.island.asked(), [Some("main".to_owned())]);

    let mac_world = World::macos();
    let mut mac_fake = mac_world.fake().system("macos").locale("en").start();
    mac_fake.show(&page());
    mac_fake.click(&page(), "Open Activity Monitor");
    assert_eq!(
        mac_world.desk.launched(),
        ["/System/Applications/Utilities/Activity Monitor.app"]
    );
}

#[test]
fn widgets_poll_at_2s_handle_five_thousand_processes_and_stop_when_hidden() {
    let world = World::windows();
    let many: Vec<ProgramUse> = (0..5_000_u32)
        .map(|i| {
            let group = i % 100;
            ProgramUse::new()
                .with_name(format!("App{group:03}.exe"))
                .with_count(1)
                .with_cpu_percent(0.2)
                .with_memory_bytes(u64::from(group + 1) * 10 * 1024 * 1024)
                .with_path(None)
                .with_is_self(false)
        })
        .collect();
    world.sysinfo.set_programs(many);

    let mut fake = world.fake().start();
    let empty_small = render_at_frame(
        "windows",
        "zh-CN",
        "auto",
        &status_widget(),
        Frame::new(208, 144, true),
        false,
    );
    let empty_json = serde_json::to_string(&empty_small).expect("empty small json");
    assert!(empty_json.contains("–"));
    assert!(empty_json.contains("查看占用内存最多的应用"));

    fake.show(&status_widget());
    assert_eq!(world.timer.set_for(SAMPLE_TIMER), Some(2_000));
    assert!(
        world.timer.waits().len() >= 2,
        "5,000 processes in widget sample must yield via Pace, waits={:?}",
        world.timer.waits()
    );
    let top_rows = fake.rows(&status_widget(), WIDGET_APPS_LIST_ID, 0, 10);
    assert_eq!(top_rows.len(), 5);
    assert_eq!(top_rows[0].title[0].text, "App099");

    fake.hide(&status_widget());
    assert!(world.timer.set_ids().is_empty());

    fake.show(&network_widget());
    assert_eq!(world.timer.set_for(SAMPLE_TIMER), Some(2_000));
    for step in 1..=30_u64 {
        world.sysinfo.set_network(step * 100_000, step * 20_000);
        tick(&mut fake, 2_000);
    }
    assert_eq!(fake.plugin().widget_downs.len(), 24);
    assert!(shows(&mut fake, &network_widget(), "最近网速走势"));

    fake.hide(&network_widget());
    assert!(world.timer.set_ids().is_empty());
}

#[test]
fn missing_sysinfo_not_ready_runtime_error_and_monitor_service_snapshot() {
    let missing_world = World::windows();
    let mut unserved = missing_world.fake_without_sysinfo().start();
    unserved.show(&page());
    let pending_id = unserved.calls().first().expect("sysinfo base call").id;
    unserved.fail(pending_id, Failure::NOT_READY, "sysinfo/v1 not implemented");
    assert!(shows(&mut unserved, &page(), "暂时无法读取系统状态"));
    assert!(shows(&mut unserved, &page(), "这一版还读不到这台电脑的系统状态。"));
    assert!(!shows(&mut unserved, &page(), "sysinfo"));
    assert!(unserved.trail("bar").is_none());

    let world = World::windows();
    world.sysinfo.fail_with("failed", "driver offline");
    let mut fake = world.fake().start();
    fake.show(&page());
    assert!(shows(&mut fake, &page(), "driver offline"));

    world.sysinfo.clear_failure();
    fake.click(&page(), "刷新");
    assert!(shows(&mut fake, &page(), "Ryzen 7 7840HS"));

    let shared = system_monitor::monitor::SharedMonitor::default();
    let expected_snap = system_monitor::monitor::MonitorSnapshot {
        system: "windows".to_owned(),
        sampling: true,
        updated_at: FIXED_NOW_MS,
        sample: fake.plugin().sample.clone(),
    };
    let expected_hist = fake.plugin().history.clone().snapshot(fake.now());
    shared.set(expected_snap.clone(), expected_hist.clone());

    let wire = <SystemMonitorV1 as fuyu_plugin::api::Contract>::serve(std::sync::Arc::new(
        system_monitor::monitor::MonitorService { shared },
    ));
    let client = <SystemMonitorV1 as fuyu_plugin::api::Contract>::proxy(wire);

    let mut snap_fut = client.snapshot(Caller::default(), ());
    let mut hist_fut = client.history(Caller::default(), ());
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    let std::task::Poll::Ready(Ok(got_snap)) = snap_fut.as_mut().poll(&mut cx) else {
        panic!("snapshot ready");
    };
    let std::task::Poll::Ready(Ok(got_hist)) = hist_fut.as_mut().poll(&mut cx) else {
        panic!("history ready");
    };
    assert_eq!(got_snap, expected_snap);
    assert_eq!(got_hist.points.len(), 1);
}

#[test]
fn the_icon_is_an_outline_the_island_can_tint() {
    let icon = include_str!("../assets/icon.svg");
    assert!(icon.contains("stroke=\"currentColor\""));
    assert!(!icon.contains("<rect"));
}

#[test]
fn a_short_status_widget_leaves_room_for_the_memory_ring() {
    let frame = Frame::new(96, 98, true);
    let card = render_at_frame("macos", "zh-CN", "auto", &status_widget(), frame, true);
    let json = serde_json::to_string(&card).expect("card json");
    assert!(!json.contains("系统状态"));
    assert!(json.contains("内存"));
    assert!(json.contains("查看占用内存最多的应用"));
}

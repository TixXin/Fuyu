use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use fuyu_contracts_island as island;
use fuyu_plugin::api::Contract;
use fuyu_system_base::blob;
use fuyu_system_base::timer::{FakeTimer, Pace};
use fuyu_system_data::fs;
use fuyu_system_desktop::apps;
use fuyu_system_image::image;
use fuyu_system_legacy as legacy;
use fuyu_system_machine::power;
use system_monitor::format::{
    format_bar_rate, format_bytes, format_disk_bytes, format_gb, format_rate, format_short_bytes,
    format_short_disk_bytes, format_widget_memory, recent_summary,
};
use system_monitor::history::{
    FIXED_ZONE_MS, HISTORY_LIMIT, HISTORY_WINDOW_MS, History, HistoryPoint, ThermalZoneGuard,
};
use fuyu_system_machine::sysinfo::{CpuTemperature, DedicatedGpu, GpuAdapter, GpuEngine as RawEngine, GpuSource, ProgramUse, SharedGpu};
use system_monitor::model::{
    AlertLevel, CPU_TEMP_THRESHOLD, CPU_THRESHOLD, DISK_THRESHOLD, GPU_TEMP_THRESHOLD, GPU_THRESHOLD, GpuEngineId,
    Layout, MEMORY_THRESHOLD, PROGRAMS_LIMIT, Reading, WIDGET_TOP_LIMIT, battery_level, decode_vis, is_two_columns,
    level_of, normalize_program_name, rank_programs_paced, resolve_gpu, rows_for, short_gpu_name,
};
use system_monitor::icons::{AT_ONCE, Icons};
use system_monitor::services;

fn part_of<Slim: Contract, Whole: Contract>() {
    assert_eq!(Slim::NAME, Whole::NAME);
    for method in Slim::METHODS {
        assert!(Whole::METHODS.contains(method), "{} has no method {method}", Whole::NAME);
        let waits = |all: &[(&str, u32)]| all.iter().find(|(name, _)| name == method).map(|(_, secs)| *secs);
        assert_eq!(waits(Slim::WITHIN), waits(Whole::WITHIN), "{} {method}", Whole::NAME);
    }
    for state in Slim::STATES {
        assert!(Whole::STATES.contains(state), "{} has no state {state}", Whole::NAME);
    }
    for event in Slim::EVENTS {
        assert!(Whole::EVENTS.contains(event), "{} has no event {event}", Whole::NAME);
    }
}

fn poll_now<T>(future: impl Future<Output = T>) -> T {
    let mut pinned = Box::pin(future);
    match pinned.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("FakeTimer wait resolves immediately"),
    }
}

#[test]
fn slim_service_declarations_match_sdk_contracts() {
    part_of::<services::FsV1, fs::FsV1>();
    part_of::<services::LegacyV1, legacy::LegacyV1>();
    part_of::<services::PicturesV1, image::ImageV1>();
    part_of::<services::HeldV1, blob::BlobV1>();
    part_of::<services::AppsV1, apps::AppsV1>();
    part_of::<services::IslandV1, island::IslandV1>();
    part_of::<services::PowerV1, power::PowerV1>();
}

#[test]
fn byte_and_rate_formats_respect_platform_and_bar_width_budget() {
    assert_eq!(format_bytes(0), "0 B");
    assert_eq!(format_bytes(512), "1 KB");
    assert_eq!(format_bytes(24 * 1024 * 1024), "24 MB");
    assert_eq!(format_bytes(2_684_354_560), "2.5 GB");

    assert_eq!(format_short_bytes(0), "0B");
    assert_eq!(format_short_bytes(512 * 1024), "512K");
    assert_eq!(format_short_bytes(4 * 1024 * 1024 * 1024), "4.0G");

    assert_eq!(format_disk_bytes(500_000_000_000, "macos"), "500.0 GB");
    assert_eq!(format_disk_bytes(500_000_000_000, "windows"), "465.7 GB");
    assert_eq!(format_short_disk_bytes(250_000_000_000, "macos"), "250G");
    assert_eq!(format_short_disk_bytes(250 * 1024 * 1024 * 1024, "windows"), "250G");

    assert_eq!(format_rate(0), "0 B/s");
    assert_eq!(format_rate(1536), "1.5 KB/s");
    assert_eq!(format_rate(125 * 1024 * 1024), "125 MB/s");

    assert_eq!(format_gb(16 * 1024 * 1024 * 1024), "16.0");
    assert_eq!(format_widget_memory(0), "0 MB");
    assert_eq!(format_widget_memory(420 * 1024 * 1024), "420 MB");
    assert_eq!(format_widget_memory(1_610_612_736), "1.5 GB");
    assert_eq!(format_widget_memory(12 * 1024 * 1024 * 1024), "12.0 GB");

    for sample in [
        0_u64,
        9,
        999,
        1_000,
        1_536,
        9_900,
        10_240,
        999_999,
        1_048_576,
        99_000_000,
        1_073_741_824,
        999_000_000_000,
        5_000_000_000_000,
    ] {
        let formatted = format_bar_rate(sample);
        assert!(
            formatted.chars().count() <= 4,
            "bar rate '{formatted}' for {sample} exceeded 4 chars"
        );
    }
}

#[test]
fn alert_thresholds_and_battery_charging_rules_match_spec() {
    assert_eq!(level_of(Some(69.9), CPU_THRESHOLD), AlertLevel::Normal);
    assert_eq!(level_of(Some(70.0), CPU_THRESHOLD), AlertLevel::Warm);
    assert_eq!(level_of(Some(90.0), CPU_THRESHOLD), AlertLevel::Hot);

    assert_eq!(level_of(Some(70.0), GPU_THRESHOLD), AlertLevel::Warm);
    assert_eq!(level_of(Some(90.0), GPU_THRESHOLD), AlertLevel::Hot);

    assert_eq!(level_of(Some(79.9), MEMORY_THRESHOLD), AlertLevel::Normal);
    assert_eq!(level_of(Some(80.0), MEMORY_THRESHOLD), AlertLevel::Warm);
    assert_eq!(level_of(Some(92.0), MEMORY_THRESHOLD), AlertLevel::Hot);

    assert_eq!(level_of(Some(75.0), CPU_TEMP_THRESHOLD), AlertLevel::Warm);
    assert_eq!(level_of(Some(90.0), CPU_TEMP_THRESHOLD), AlertLevel::Hot);

    assert_eq!(level_of(Some(75.0), GPU_TEMP_THRESHOLD), AlertLevel::Warm);
    assert_eq!(level_of(Some(87.0), GPU_TEMP_THRESHOLD), AlertLevel::Hot);

    assert_eq!(level_of(Some(85.0), DISK_THRESHOLD), AlertLevel::Warm);
    assert_eq!(level_of(Some(95.0), DISK_THRESHOLD), AlertLevel::Hot);

    assert_eq!(battery_level(21.0, false), AlertLevel::Normal);
    assert_eq!(battery_level(20.0, false), AlertLevel::Warm);
    assert_eq!(battery_level(10.0, false), AlertLevel::Hot);
    assert_eq!(battery_level(5.0, true), AlertLevel::Normal);
}

#[test]
fn history_window_trims_to_five_minutes_and_replaces_equal_timestamps() {
    let mut history = History::default();
    history.add(HistoryPoint {
        at: 10_000,
        cpu: 20.0,
        gpu: Some(10.0),
        down: Some(100),
        up: Some(50),
    });
    history.add(HistoryPoint {
        at: 10_000,
        cpu: 45.0,
        gpu: Some(30.0),
        down: Some(400),
        up: Some(90),
    });
    assert_eq!(history.len(), 1);
    assert_eq!(history.points()[0].cpu, 45.0);

    history.add(HistoryPoint {
        at: 9_000,
        cpu: 99.0,
        gpu: None,
        down: None,
        up: None,
    });
    assert_eq!(history.len(), 1);
    assert_eq!(history.points()[0].cpu, 45.0);

    for step in 1..=350_u64 {
        history.add(HistoryPoint {
            at: 10_000 + step * 1_000,
            cpu: (step % 100) as f64,
            gpu: None,
            down: None,
            up: None,
        });
    }
    assert!(history.len() <= HISTORY_LIMIT);
    let snap = history.snapshot(10_000 + 350_000);
    assert_eq!(snap.window_ms, HISTORY_WINDOW_MS);
    assert!(snap.points.first().expect("first").at >= 10_000 + 350_000 - HISTORY_WINDOW_MS);

    let summary = recent_summary(&[20.0, 40.0, 90.0], |v| format!("{:.0}%", v.round()));
    assert_eq!(summary, Some(("50%".to_owned(), "90%".to_owned())));
}

#[test]
fn thermal_zone_guard_prefers_sensor_and_hides_fixed_placeholder_zone() {
    let mut guard = ThermalZoneGuard::default();
    let base_at = 1_000_000_u64;

    let sensor_and_zone = Some(CpuTemperature::new().with_sensor_c(Some(58.2)).with_zone_c(Some(27.8)));
    assert_eq!(guard.evaluate(sensor_and_zone, 10.0, base_at), Reading::Ok(58.2));
    assert_eq!(
        guard.evaluate(sensor_and_zone, 80.0, base_at + FIXED_ZONE_MS + 10_000),
        Reading::Ok(58.2)
    );

    let zone_only = Some(CpuTemperature::new().with_sensor_c(None).with_zone_c(Some(27.8)));
    let mut flat_guard = ThermalZoneGuard::default();
    assert_eq!(flat_guard.evaluate(zone_only, 15.0, base_at), Reading::Ok(27.8));
    assert_eq!(
        flat_guard.evaluate(zone_only, 25.0, base_at + FIXED_ZONE_MS + 5_000),
        Reading::Ok(27.8)
    );
    assert_eq!(flat_guard.remembered(), None);

    let mut swing_guard = ThermalZoneGuard::default();
    assert_eq!(swing_guard.evaluate(zone_only, 12.0, base_at), Reading::Ok(27.8));
    assert_eq!(
        swing_guard.evaluate(zone_only, 55.0, base_at + 120_000),
        Reading::Ok(27.8)
    );
    assert_eq!(
        swing_guard.evaluate(zone_only, 20.0, base_at + FIXED_ZONE_MS),
        Reading::Absent
    );
    assert_eq!(swing_guard.remembered(), Some(27.8));

    let mut restarted = ThermalZoneGuard::with_remembered(swing_guard.remembered());
    assert_eq!(restarted.evaluate(zone_only, 10.0, base_at + 900_000), Reading::Absent);

    let moved_zone = Some(CpuTemperature::new().with_sensor_c(None).with_zone_c(Some(46.5)));
    assert_eq!(
        restarted.evaluate(moved_zone, 30.0, base_at + 905_000),
        Reading::Ok(46.5)
    );
    assert_eq!(restarted.remembered(), None);
}

#[test]
fn gpu_resolution_picks_largest_vram_adapter_merges_nvidia_and_marks_mac_shared() {
    assert_eq!(short_gpu_name(Some("NVIDIA GeForce RTX 4070")), "RTX 4070");
    assert_eq!(short_gpu_name(Some("AMD Radeon(TM) 780M")), "780M");
    assert_eq!(short_gpu_name(Some("Intel(R) Arc(TM) A770")), "A770");
    assert_eq!(short_gpu_name(None), "GPU");

    let source = GpuSource::new()
        .with_nvidia(Some(DedicatedGpu::new()
            .with_name(Some("NVIDIA GeForce RTX 4070".to_owned()))
            .with_percent(Some(31.0))
            .with_temperature_c(Some(68.0))
            .with_memory_used_bytes(Some(6 * 1024 * 1024 * 1024))
            .with_memory_total_bytes(Some(12 * 1024 * 1024 * 1024))
            .with_power_w(Some(140.0))))
        .with_adapters(vec![
            GpuAdapter::new()
                .with_id("igpu".to_owned())
                .with_name(Some("AMD Radeon(TM) 780M".to_owned()))
                .with_memory_used_bytes(Some(512 * 1024 * 1024))
                .with_engines(vec![RawEngine::new().with_kind("3D".to_owned()).with_percent(95.0)]),
            GpuAdapter::new()
                .with_id("dgpu".to_owned())
                .with_name(Some("NVIDIA GeForce RTX 4070".to_owned()))
                .with_memory_used_bytes(Some(5 * 1024 * 1024 * 1024))
                .with_engines(vec![
                    RawEngine::new().with_kind("3D".to_owned()).with_percent(44.0),
                    RawEngine::new().with_kind("Copy".to_owned()).with_percent(12.0),
                    RawEngine::new().with_kind("VideoDecode".to_owned()).with_percent(27.0),
                    RawEngine::new().with_kind("VideoEncode".to_owned()).with_percent(9.0),
                ]),
        ])
        .with_shared(None)
        .with_pending(false);

    let resolved = resolve_gpu(&source, 32 * 1024 * 1024 * 1024)
        .value()
        .cloned()
        .expect("gpu ok");
    assert_eq!(resolved.percent, Some(44.0));
    assert_eq!(resolved.temperature_c, Some(68.0));
    assert_eq!(resolved.power_w, Some(140.0));
    assert_eq!(resolved.memory_used_bytes, Some(6 * 1024 * 1024 * 1024));
    assert_eq!(resolved.memory_total_bytes, Some(12 * 1024 * 1024 * 1024));
    assert!(!resolved.memory_shared);
    assert_eq!(resolved.engines.len(), 4);
    assert_eq!(resolved.engines[0].id, GpuEngineId::ThreeD);
    assert_eq!(resolved.engines[0].percent, 44.0);
    assert_eq!(resolved.engines[2].id, GpuEngineId::Decode);
    assert_eq!(resolved.engines[2].percent, 27.0);

    let mac_source = GpuSource::new()
        .with_nvidia(None)
        .with_adapters(Vec::new())
        .with_shared(Some(SharedGpu::new()
            .with_name(Some("Apple M3".to_owned()))
            .with_percent(37.0)
            .with_memory_used_bytes(Some(2 * 1024 * 1024 * 1024))))
        .with_pending(false);
    let mac_gpu = resolve_gpu(&mac_source, 16 * 1024 * 1024 * 1024)
        .value()
        .cloned()
        .expect("mac gpu ok");
    assert!(mac_gpu.memory_shared);
    assert_eq!(mac_gpu.memory_total_bytes, Some(16 * 1024 * 1024 * 1024));
}

#[test]
fn program_normalization_decodes_mac_vis_and_paces_five_thousand_processes() {
    let encoded_music = "M-fM-1M-=M-fM-0M-4M-iM^_M-3M-dM-9M^P";
    assert_eq!(decode_vis(encoded_music), "汽水音乐");
    assert_eq!(decode_vis("M-Audio"), "M-Audio");
    assert_eq!(
        normalize_program_name(
            "/Applications/QQ.app/Contents/Frameworks/QQ Helper (Renderer).app/Contents/MacOS/QQ Helper (Renderer)",
            true
        ),
        "QQ"
    );
    assert_eq!(
        normalize_program_name(
            "/Applications/M-fM-1M-=M-fM-0M-4M-iM^_M-3M-dM-9M^P.app/Contents/MacOS/Music",
            true
        ),
        "汽水音乐"
    );
    assert_eq!(
        normalize_program_name(r"C:\Program Files\Microsoft VS Code\Code.EXE", false),
        "Code"
    );

    assert!(!is_two_columns(Layout::Auto, 599));
    assert!(is_two_columns(Layout::Auto, 600));
    assert!(!is_two_columns(Layout::Single, 800));
    assert!(is_two_columns(Layout::Double, 400));
    assert_eq!(rows_for(170, 1), 2);
    assert_eq!(rows_for(600, 2), PROGRAMS_LIMIT);

    let mut rows = Vec::with_capacity(5_000);
    for i in 0..5_000_u32 {
        let bucket = i % 250;
        rows.push(ProgramUse::new()
            .with_name(format!("C:/Program Files/Suite{bucket:03}/Worker{bucket:03}.exe"))
            .with_count(1)
            .with_cpu_percent(if bucket == 7 { 4.2 } else { 0.1 })
            .with_memory_bytes(u64::from(bucket + 1) * 1024 * 1024)
            .with_path(Some(format!("C:/Program Files/Suite{bucket:03}/Worker{bucket:03}.exe")))
            .with_is_self(false));
    }

    let timer = Arc::new(FakeTimer::default());
    let mut pace = Pace::new(timer.clone());
    let ranked = poll_now(rank_programs_paced(rows, PROGRAMS_LIMIT, false, &mut pace));
    assert!(
        timer.waits().len() >= 3,
        "expected 5,000 process entries to yield across multiple turns, got {:?}",
        timer.waits()
    );
    assert_eq!(ranked.by_cpu.len(), PROGRAMS_LIMIT);
    assert_eq!(ranked.by_memory.len(), PROGRAMS_LIMIT);
    assert_eq!(ranked.by_cpu[0].name, "Worker007");
    assert_eq!(ranked.by_cpu[0].count, 20);
    assert_eq!(ranked.by_cpu[0].cpu_percent, 84.0);
    assert_eq!(ranked.by_memory[0].name, "Worker249");
    assert_eq!(ranked.by_memory[0].count, 20);
    assert_eq!(ranked.by_memory.iter().take(WIDGET_TOP_LIMIT).count(), 5);

    let mut icons = Icons::default();
    let seen: Vec<String> = (0..6).map(|i| format!("C:/Apps/App{i}.exe")).collect();
    assert_eq!(icons.next(&seen).len(), AT_ONCE);
    assert!(icons.next(&seen).is_empty());
}

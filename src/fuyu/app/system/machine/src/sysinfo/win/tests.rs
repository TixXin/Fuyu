use std::{sync::Arc, thread, time::Duration};

use fuyu_system_machine::sysinfo::BaseRequest;

use super::{super::Sysinfo, *};

fn system() -> System {
    System::new(Arc::default(), Poller::default())
}

fn named(rows: &[(&str, f64)]) -> Vec<(String, f64)> {
    rows.iter()
        .map(|(name, value)| ((*name).to_owned(), *value))
        .collect()
}

#[test]
fn this_computer_answers_with_sensible_numbers() {
    let sysinfo = Sysinfo::new(Arc::new(system()));
    let all = BaseRequest::new().with_memory(true).with_network(true).with_cpu_temperature(true);
    let reading = sysinfo.base(all).unwrap();
    assert!(
        reading
            .cores
            .iter()
            .all(|busy| (0.0..=100.0).contains(busy)),
        "{reading:?}"
    );
    assert!(reading.cores.len() >= std::thread::available_parallelism().unwrap().get());
    assert!(!reading.cpu_model.is_empty() && !reading.hostname.is_empty());
    let used = reading.memory_used_bytes.unwrap();
    assert!(used > 0 && used < reading.memory_total_bytes && reading.uptime_sec > 0);
    let disk = sysinfo.disk().unwrap().unwrap();
    assert!(disk.free_bytes <= disk.total_bytes && disk.mount.ends_with(':'));
    let programs = sysinfo.top_programs(5).unwrap();
    assert!((5..=10).contains(&programs.len()), "{}", programs.len());
    assert!(programs.iter().all(|program| program.cpu_percent <= 100.0));
    assert!(programs.iter().any(|program| program.memory_bytes > 0));
}

#[test]
fn graphics_need_two_looks_and_are_let_go_of_when_nobody_looks() {
    let system = system();
    let request = GpuRequest::new().with_detail(true).with_memory(true);
    let first = system.gpu(request).unwrap();
    assert!(first.adapters.is_empty());
    thread::sleep(Duration::from_millis(500));
    let second = system.gpu(request).unwrap();
    assert!(!second.pending);
    let mut engines = second.adapters.iter().flat_map(|card| &card.engines);
    assert!(engines.all(|engine| (0.0..=100.0).contains(&engine.percent)));
    assert!(lock(&system.kept).graphics.is_some() && lock(&system.sweeping).is_some());
}

#[test]
fn engines_add_up_over_programs_and_software_cards_are_left_out() {
    let engines = named(&[
        (
            "pid_4_luid_0x00000000_0x0000C2F9_phys_0_eng_0_engtype_3D",
            30.0,
        ),
        (
            "pid_9_luid_0x00000000_0x0000C2F9_phys_0_eng_0_engtype_3D",
            25.0,
        ),
        (
            "pid_9_luid_0x00000000_0x0000C2F9_phys_0_eng_3_engtype_VideoDecode",
            7.0,
        ),
        (
            "pid_9_luid_0x00000000_0x0000AAAA_phys_0_eng_0_engtype_3D",
            1.0,
        ),
        ("nonsense", 99.0),
    ]);
    let memory = named(&[("luid_0x00000000_0x0000C2F9_phys_0", 2048.0)]);
    let cards = [
        (
            "luid_0x00000000_0x0000c2f9".to_owned(),
            Some("Card".to_owned()),
        ),
        ("luid_0x00000000_0x0000aaaa".to_owned(), None),
    ];
    let found = graphics::adapters(&engines, &memory, &cards);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].name.as_deref(), found[0].memory_used_bytes),
        (Some("Card"), Some(2048))
    );
    let busy: Vec<_> = found[0]
        .engines
        .iter()
        .map(|engine| (engine.kind.as_str(), engine.percent))
        .collect();
    assert_eq!(busy, [("3D", 55.0), ("VideoDecode", 7.0)]);
}

#[test]
fn the_sensor_of_the_whole_processor_wins_over_single_cores() {
    let sensor = |id: &str, name: &str, value| (id.to_owned(), name.to_owned(), value);
    let mut all = vec![
        sensor("/gpu-nvidia/0/temperature/0", "GPU Package", 80.0),
        sensor("/intelcpu/0/temperature/0", "CPU Core #1", 61.0),
        sensor("/intelcpu/0/temperature/1", "CPU Core #2", 66.0),
    ];
    assert_eq!(sensor::pick(&all), Some(66.0));
    all.push(sensor("/intelcpu/0/temperature/8", "CPU Package", 64.0));
    assert_eq!(sensor::pick(&all), Some(64.0));
    assert_eq!(
        sensor::warmest(&named(&[("a", 3010.0), ("b", 3132.0), ("c", 0.0)])),
        Some(40.1)
    );
    assert_eq!(sensor::warmest(&[]), None);
}

#[test]
fn a_full_battery_on_mains_power_is_plugged_in_but_not_charging() {
    let read = |line, flag, percent| {
        battery(&SYSTEM_POWER_STATUS {
            ACLineStatus: line,
            BatteryFlag: flag,
            BatteryLifePercent: percent,
            ..Default::default()
        })
    };
    let full = read(1, 1, 100).unwrap();
    assert!(full.plugged_in && !full.charging);
    assert!(read(1, 9, 40).unwrap().charging);
    assert!(!read(0, 2, 40).unwrap().plugged_in);
    assert_eq!((read(1, 128, 255), read(1, 255, 255)), (None, None));
}

#[test]
fn the_state_of_the_screens_can_be_heard() {
    if !crate::desktop::available("订阅当前会话的屏幕状态") {
        return;
    }
    let watch = system().watch_displays(Box::new(|_| {})).unwrap();
    drop(watch);
}

#[test]
fn display_setting_reads_unaligned_dword_and_rejects_short_data() {
    let mut header_only = vec![0u8; offset_of!(POWERBROADCAST_SETTING, Data) + 1];
    let short_raw = unsafe { header_only.as_mut_ptr().add(1) };
    unsafe {
        short_raw
            .add(offset_of!(POWERBROADCAST_SETTING, PowerSetting))
            .cast::<windows::core::GUID>()
            .write_unaligned(GUID_SESSION_DISPLAY_STATUS);
        short_raw
            .add(offset_of!(POWERBROADCAST_SETTING, DataLength))
            .cast::<u32>()
            .write_unaligned(0);
    }
    assert_eq!(unsafe { display_status(short_raw) }, None);

    let mut bytes = vec![0u8; offset_of!(POWERBROADCAST_SETTING, Data) + 5];
    let raw = unsafe { bytes.as_mut_ptr().add(1) };
    let header = POWERBROADCAST_SETTING {
        PowerSetting: GUID_SESSION_DISPLAY_STATUS,
        DataLength: 3,
        Data: [1],
    };
    unsafe { raw.cast::<POWERBROADCAST_SETTING>().write_unaligned(header) };
    assert_eq!(unsafe { display_status(raw) }, None);
    let valid = POWERBROADCAST_SETTING {
        PowerSetting: GUID_SESSION_DISPLAY_STATUS,
        DataLength: 4,
        Data: [0],
    };
    unsafe {
        raw.cast::<POWERBROADCAST_SETTING>().write_unaligned(valid);
        raw.add(offset_of!(POWERBROADCAST_SETTING, Data))
            .cast::<u32>()
            .write_unaligned(0x0100);
    }
    assert_eq!(unsafe { display_status(raw) }, Some(true));
    unsafe {
        raw.add(offset_of!(POWERBROADCAST_SETTING, Data))
            .cast::<u32>()
            .write_unaligned(0);
    }
    assert_eq!(unsafe { display_status(raw) }, Some(false));
}

#[test]
fn graphics_cache_respects_request_fields_and_first_sample_window() {
    use fuyu_system_machine::sysinfo::DedicatedGpu;

    let minimal = GpuRequest::new().with_detail(false).with_memory(false);
    let detailed = GpuRequest::new().with_detail(true).with_memory(true);
    assert!(graphics::needs_nvidia_refresh(minimal, detailed));
    assert!(!graphics::needs_nvidia_refresh(detailed, minimal));

    let full = GpuSource::new().with_nvidia(Some(
        DedicatedGpu::new()
            .with_name(Some("RTX".into()))
            .with_percent(Some(42.0))
            .with_power_w(Some(95.0))
            .with_memory_used_bytes(Some(1024))
            .with_memory_total_bytes(Some(8192)),
    ));
    let trimmed = graphics::shaped(&full, minimal).nvidia.unwrap();
    assert_eq!(trimmed.percent, Some(42.0));
    assert_eq!(trimmed.name, None);
    assert_eq!(trimmed.power_w, None);
    assert_eq!(trimmed.memory_used_bytes, None);
    assert_eq!(trimmed.memory_total_bytes, None);

    let start = Instant::now();
    assert!(graphics::still_pending(
        true,
        false,
        Some(start),
        start + Duration::from_millis(50)
    ));
    assert!(!graphics::still_pending(
        true,
        false,
        Some(start),
        start + Duration::from_millis(250)
    ));
    assert!(!graphics::still_pending(
        true,
        true,
        Some(start),
        start + Duration::from_millis(50)
    ));
}

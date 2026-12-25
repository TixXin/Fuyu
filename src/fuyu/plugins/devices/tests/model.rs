use std::collections::HashMap;

use devices::model::batteries::{
    BleBattery, ClassicBattery, ClassicKind, HidBatteryReading, MacAudioOutput, MacReading, MacTransport, ProfiledDevice, access_readings,
    add_access_batteries, add_receiver_devices, address_in_instance_id, bluetooth_address, classify_macos_audio, collect, hid_reading,
    is_device_root, kind_from_appearance, kind_from_hid, kind_from_minor_type, logitech_product_in_instance_id, lowest_battery,
    merge_macos_peripherals, merge_peripherals, rough_minutes, sort_for_display,
};
use devices::model::hidpp::HidPeripheral;
use devices::model::low_battery::{
    LowBatterySample, PeripheralLowBatteryAlert, PeripheralLowBatteryMonitor, normalize_threshold, rearm_threshold,
};
use devices::model::tracker::{BATTERY_WAIT_POLLS, OutputCache, OutputTracker, PeripheralTracker, PowerTracker, QUIET_RECONNECT_MS};
use devices::model::{
    AudioKind, BatteryDeviceKind, DeviceAlert, IDLE_BATTERY_WAIT_SECS, Output, Peripheral, PeripheralBattery, PeripheralKind, PollIntervals,
    PowerMode, PowerRuntimeState, loop_wait_secs, poll_intervals,
};

fn output(id: &str, form_factor: u32, enumerator: &str, device: &str) -> Output {
    Output::classify(id.into(), format!("name {id}"), form_factor, enumerator, Some(device.into())).expect("announced")
}

fn levels(pairs: &[(&str, u8)]) -> HashMap<String, u8> {
    pairs.iter().map(|(device, level)| ((*device).to_owned(), *level)).collect()
}

fn mouse(battery: Option<u8>) -> Peripheral {
    Peripheral { device: "m".into(), name: "Magic Mouse".into(), kind: PeripheralKind::Mouse, battery, silent_for_secs: None }
}

#[test]
fn output_classification_and_failed_reading_cache() {
    assert!(Output::classify("a".into(), "Speakers".into(), 1, "HDAUDIO", None).is_none());
    assert!(Output::classify("a".into(), "Monitor".into(), 9, "HDAUDIO", None).is_none());
    assert_eq!(output("a", 3, "HDAUDIO", "x").kind, AudioKind::Headphones);
    assert_eq!(output("a", 5, "USB", "x").kind, AudioKind::Headset);
    let speaker = output("a", 1, "BTHENUM", "x");
    assert_eq!((speaker.kind, speaker.bluetooth), (AudioKind::Speaker, true));

    for epoch in [None, Some(2)] {
        let mut cache = OutputCache::default();
        assert_eq!(cache.read(epoch.map(|_| 1), || None), None);
        let mut tracker = OutputTracker::default();
        let there = vec![output("a", 3, "USB", "x")];
        tracker.update(cache.read(epoch.map(|_| 1), || Some(there.clone())).unwrap(), &HashMap::new());
        assert!(tracker.update(cache.read(epoch, || None).unwrap(), &HashMap::new()).is_empty());
        let mut asked = false;
        let gone = cache.read(epoch, || {
            asked = true;
            Some(Vec::new())
        });
        assert!(asked);
        assert_eq!(tracker.update(gone.unwrap(), &HashMap::new()).len(), 1);
    }
}

#[test]
fn audio_connect_wait_and_disconnect_rules() {
    let mut tracker = OutputTracker::default();
    assert!(tracker.update(vec![output("init", 3, "USB", "init")], &HashMap::new()).is_empty());

    let wired = tracker.update(vec![output("init", 3, "USB", "init"), output("w", 3, "HDAUDIO", "w")], &HashMap::new());
    assert_eq!(wired, [DeviceAlert::AudioConnected { name: "name w".into(), device: AudioKind::Headphones, battery: None }]);

    let both = vec![
        output("init", 3, "USB", "init"),
        output("w", 3, "HDAUDIO", "w"),
        output("hands-free", 5, "BTHHFENUM", "bt"),
        output("stereo", 3, "BTHENUM", "bt"),
    ];
    assert!(tracker.update(both.clone(), &HashMap::new()).is_empty());
    assert!(tracker.wants_batteries());
    let alerts = tracker.update(both, &levels(&[("bt", 80)]));
    assert_eq!(alerts, [DeviceAlert::AudioConnected { name: "name stereo".into(), device: AudioKind::Headphones, battery: Some(80) }]);
    assert!(!tracker.wants_batteries());

    let mut no_bat = OutputTracker::default();
    no_bat.update(Vec::new(), &HashMap::new());
    let spk = vec![output("s", 1, "BTHENUM", "s")];
    for _ in 0..BATTERY_WAIT_POLLS {
        assert!(no_bat.update(spk.clone(), &HashMap::new()).is_empty());
    }
    assert_eq!(
        no_bat.update(spk, &HashMap::new()),
        [DeviceAlert::AudioConnected { name: "name s".into(), device: AudioKind::Speaker, battery: None }]
    );

    let mut leave_early = OutputTracker::default();
    leave_early.update(Vec::new(), &HashMap::new());
    assert!(leave_early.update(vec![output("s", 3, "BTHENUM", "s")], &HashMap::new()).is_empty());
    assert!(leave_early.update(Vec::new(), &HashMap::new()).is_empty());
    assert!(!leave_early.wants_batteries());
}

#[test]
fn peripheral_quiet_reconnect_and_late_battery_rules() {
    let mut tracker = PeripheralTracker::default();
    assert!(tracker.update(&[mouse(Some(80))], 15_000).is_empty());

    let mut fresh = PeripheralTracker::default();
    assert!(fresh.update(&[], 15_000).is_empty());
    assert!(fresh.update(&[mouse(None)], 30_000).is_empty());
    assert_eq!(
        fresh.update(&[mouse(Some(60))], 45_000),
        vec![DeviceAlert::PeripheralConnected { name: "Magic Mouse".into(), device: PeripheralKind::Mouse, battery: 60 }]
    );

    assert!(fresh.update(&[], 60_000).is_empty());
    assert!(fresh.update(&[mouse(Some(60))], 60_000 + 3_600_000).is_empty());
    assert!(fresh.update(&[], 60_000 + 3_700_000).is_empty());
    assert_eq!(
        fresh.update(&[mouse(Some(60))], 60_000 + 3_700_000 + QUIET_RECONNECT_MS),
        vec![DeviceAlert::PeripheralConnected { name: "Magic Mouse".into(), device: PeripheralKind::Mouse, battery: 60 }]
    );

    let mut dropped = PeripheralTracker::default();
    dropped.update(&[], 0);
    assert!(dropped.update(&[mouse(None)], 15_000).is_empty());
    assert!(dropped.update(&[], 30_000).is_empty());
    assert_eq!(
        dropped.update(&[mouse(Some(70))], 45_000),
        vec![DeviceAlert::PeripheralConnected { name: "Magic Mouse".into(), device: PeripheralKind::Mouse, battery: 70 }]
    );
}

#[test]
fn power_tracker_alerts_only_on_change() {
    let mut tracker = PowerTracker::default();
    assert_eq!(tracker.update(Some(false), Some(60)), None);
    assert_eq!(tracker.update(Some(false), Some(59)), None);
    assert_eq!(tracker.update(Some(true), Some(59)), Some(DeviceAlert::PowerConnected { battery: Some(59) }));
    assert_eq!(tracker.update(None, None), None);
    assert_eq!(tracker.update(Some(false), Some(80)), Some(DeviceAlert::PowerDisconnected { battery: Some(80) }));
}

#[test]
fn low_battery_monitor_hysteresis_deferred_queue_and_threshold() {
    assert_eq!(normalize_threshold(f64::NAN), 20);
    assert_eq!(normalize_threshold(0.0), 5);
    assert_eq!(normalize_threshold(22.0), 20);
    assert_eq!(normalize_threshold(23.0), 25);
    assert_eq!(normalize_threshold(80.0), 50);
    assert_eq!(rearm_threshold(20), 30);

    let sample = |id: &str, name: &str, battery, charging| LowBatterySample { id: id.into(), name: name.into(), battery, charging };
    let alert = |id: &str, name: &str, battery| PeripheralLowBatteryAlert { id: id.into(), name: name.into(), battery };

    let mut monitor = PeripheralLowBatteryMonitor::new(true, 20, 0);
    assert_eq!(monitor.ingest(&[sample("m", "Mouse", 25, false)], Some(1)), vec![]);
    assert_eq!(monitor.ingest(&[sample("m", "Mouse", 20, false)], Some(2)), vec![alert("m", "Mouse", 20)]);
    assert_eq!(monitor.ingest(&[sample("m", "Mouse", 15, false)], Some(3)), vec![]);
    assert_eq!(monitor.ingest(&[sample("m", "Mouse", 29, false)], Some(4)), vec![]);
    assert_eq!(monitor.ingest(&[sample("m", "Mouse", 30, false)], Some(5)), vec![]);
    assert_eq!(monitor.ingest(&[sample("m", "Mouse", 20, false)], Some(6)), vec![alert("m", "Mouse", 20)]);

    assert_eq!(monitor.ingest(&[sample("m", "Mouse", 18, true)], Some(7)), vec![]);
    assert_eq!(monitor.ingest(&[sample("m", "Mouse", 18, false)], Some(8)), vec![alert("m", "Mouse", 18)]);

    assert_eq!(monitor.ingest(&[], Some(9)), vec![]);
    assert!(monitor.warned_ids().contains("m"));
    assert_eq!(monitor.ingest(&[sample("m", "Mouse", 17, false)], Some(10)), vec![]);

    let mut deferred = PeripheralLowBatteryMonitor::new(true, 20, 0);
    assert_eq!(deferred.set_shown(false, &[]), vec![]);
    assert_eq!(deferred.ingest(&[sample("m", "Mouse", 18, false), sample("k", "Keys", 15, false)], Some(1)), vec![]);
    assert_eq!(deferred.ingest(&[sample("m", "Mouse", 17, false), sample("k", "Keys", 15, true)], Some(2)), vec![]);
    assert_eq!(deferred.set_shown(true, &[]), vec![alert("m", "Mouse", 17)]);

    let mut queued = PeripheralLowBatteryMonitor::new(true, 20, 0);
    assert_eq!(queued.ingest(&[sample("m", "Mouse", 15, false), sample("k", "Keys", 12, false)], Some(1)).len(), 2);
    assert_eq!(queued.set_shown(false, &["k".to_owned()]), vec![]);
    assert_eq!(queued.set_shown(true, &[]), vec![alert("k", "Keys", 12)]);

    let mut policy = PeripheralLowBatteryMonitor::new(true, 20, 0);
    policy.ingest(&[sample("m", "Mouse", 28, false)], Some(1));
    assert_eq!(policy.set_policy(true, 30, None), vec![alert("m", "Mouse", 28)]);
    assert_eq!(policy.set_policy(true, 15, None), vec![]);
    assert!(!policy.warned_ids().contains("m"));

    let mut reenable = PeripheralLowBatteryMonitor::new(true, 20, 0);
    assert_eq!(reenable.ingest(&[sample("m", "Mouse", 15, false)], Some(1)).len(), 1);
    assert_eq!(reenable.set_policy(false, 20, Some(1)), vec![]);
    assert_eq!(reenable.set_policy(true, 20, Some(2)), vec![]);
    assert_eq!(reenable.ingest(&[sample("m", "Mouse", 15, false)], Some(2)), vec![]);
    assert_eq!(reenable.ingest(&[sample("m", "Mouse", 15, false)], Some(3)).len(), 1);
}

#[test]
fn battery_collection_sorting_stale_filtering_and_matching() {
    let list = collect(
        &[output("buds-out", 3, "BTHENUM", "buds"), output("buds-mic", 5, "BTHENUM", "buds")],
        &levels(&[("buds", 140)]),
        &[
            Peripheral { device: "slot-1".into(), name: "MX Master".into(), kind: PeripheralKind::Mouse, battery: Some(8), silent_for_secs: Some(3_600) },
            Peripheral { device: "slot-2".into(), name: "MX Keys".into(), kind: PeripheralKind::Keyboard, battery: Some(40), silent_for_secs: Some(59 * 60) },
        ],
    );
    assert_eq!(list.len(), 3);
    assert_eq!(list.iter().find(|i| i.id == "buds").unwrap().battery, 100);
    assert_eq!(list.iter().find(|i| i.id == "slot-1").unwrap().last_seen_minutes, Some(60));
    assert_eq!(list.iter().find(|i| i.id == "slot-2").unwrap().last_seen_minutes, Some(55));
    assert_eq!(lowest_battery(&list).map(|i| i.id.as_str()), Some("slot-2"));

    let sorted = sort_for_display(&list);
    assert_eq!(sorted[0].id, "buds");
    assert_eq!(rough_minutes(179 * 60), 120);
    assert_eq!(rough_minutes(17 * 60), 15);
    assert_eq!(rough_minutes(2 * 60), 0);

    let only_stale = vec![PeripheralBattery {
        id: "old".into(),
        name: "Old".into(),
        kind: BatteryDeviceKind::Mouse,
        battery: 5,
        last_seen_minutes: Some(60),
        charging: false,
    }];
    assert!(lowest_battery(&only_stale).is_none());

    assert_eq!(bluetooth_address("A4:C1:38:10:F2:E1"), Some("A4C13810F2E1".into()));
    assert_eq!(bluetooth_address("000000000000"), None);
    assert_eq!(address_in_instance_id(r"BTHLE\DEV_E1A2B3C4D5E6\7&1A2B3C4D&0"), Some("E1A2B3C4D5E6".into()));
    assert_eq!(
        logitech_product_in_instance_id(r"BTHLEDEVICE\{0000180F-0000-1000-8000-00805F9B34FB}_Dev_VID&02046d_PID&b023_REV&0011"),
        Some(0xB023)
    );
    assert!(is_device_root(r"BTHLE\Dev_e1a2b3c4d5e6\7&1"));
    assert_eq!(kind_from_hid("Pixel 8", false, false), None);
    assert_eq!(kind_from_hid("罗技键盘", true, true), Some(PeripheralKind::Keyboard));
    assert_eq!(kind_from_appearance(0x03C2), Some(PeripheralKind::Mouse));
    assert_eq!(kind_from_minor_type("Trackpad"), Some(PeripheralKind::Trackpad));

    let merged = merge_peripherals(
        vec![
            Peripheral { device: "A".into(), name: "A".into(), kind: PeripheralKind::Mouse, battery: Some(80), silent_for_secs: None },
            Peripheral { device: "B".into(), name: "B".into(), kind: PeripheralKind::Mouse, battery: None, silent_for_secs: None },
        ],
        vec![
            Peripheral { device: "A".into(), name: "A".into(), kind: PeripheralKind::Mouse, battery: Some(75), silent_for_secs: None },
            Peripheral { device: "B".into(), name: "B".into(), kind: PeripheralKind::Mouse, battery: Some(40), silent_for_secs: None },
        ],
    );
    assert_eq!(merged[0].battery, Some(80));
    assert_eq!(merged[1].battery, Some(40));
}

#[test]
fn logitech_receiver_dedup_and_macos_merge_and_poll_intervals() {
    let master = 0xB034;
    let behind = |id: &str, silent: Option<u64>| HidPeripheral {
        device: id.into(),
        name: "MX Master 3S".into(),
        kind: PeripheralKind::Mouse,
        battery: 40,
        silent_for_secs: silent.map(|m| m * 60),
        bluetooth: vec![master],
    };
    let mut found = vec![Peripheral { device: "bt".into(), name: "MX Master 3S".into(), kind: PeripheralKind::Mouse, battery: Some(80), silent_for_secs: None }];
    add_receiver_devices(&mut found, vec![behind("slot-1", Some(3))], &[("bt".into(), master)]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].device, "bt");

    let mut pair_found = vec![Peripheral { device: "bt".into(), name: "MX Master 3S".into(), kind: PeripheralKind::Mouse, battery: Some(80), silent_for_secs: None }];
    add_receiver_devices(&mut pair_found, vec![behind("slot-1", Some(3)), behind("slot-2", Some(3))], &[("bt".into(), master)]);
    assert_eq!(pair_found.len(), 3);

    let buds = classify_macos_audio(MacAudioOutput { uid: "B4-E7-B3-CA-E4-EB:output".into(), name: "AirPods".into(), transport: MacTransport::Bluetooth, has_input: false }).unwrap();
    assert_eq!(buds.device, "B4E7B3CAE4EB");
    assert!(classify_macos_audio(MacAudioOutput { uid: "BuiltIn".into(), name: "Speaker".into(), transport: MacTransport::Other, has_input: false }).is_none());

    let merged_mac = merge_macos_peripherals(
        vec![ProfiledDevice { key: "D12233445566".into(), name: "MX Keys".into(), minor_type: "Keyboard".into(), battery: None, logitech_product: None }],
        vec![hid_reading(HidBatteryReading { key: "D12233445566".into(), name: "MX Keys".into(), usage_page: Some(1), usage: Some(6), battery: 42 })],
    );
    assert_eq!(merged_mac[0].battery, Some(42));

    let mut bt_bat = HashMap::from([("B4E7B3CAE4EB".to_owned(), 65)]);
    add_access_batteries(
        &mut bt_bat,
        &[MacAudioOutput { uid: "AA-BB-CC-DD-EE-FF:output".into(), name: "Soundcore".into(), transport: MacTransport::Bluetooth, has_input: false }],
        vec![ClassicBattery { key: "B4E7B3CAE4EB".into(), name: "AirPods".into(), kind: ClassicKind::Audio, battery: 90 }],
        vec![BleBattery { id: "u1".into(), name: "Soundcore".into(), battery: 40 }],
    );
    assert_eq!(bt_bat.get("B4E7B3CAE4EB"), Some(&65));
    assert_eq!(bt_bat.get("AABBCCDDEEFF"), Some(&40));

    let earlier = vec![MacReading { key: "D12233445566".into(), name: "MX Master 3S".into(), kind: Some(PeripheralKind::Mouse), battery: None }];
    let extra = access_readings(
        &earlier,
        vec![ClassicBattery { key: "998877665544".into(), name: "MX Keys".into(), kind: ClassicKind::Keyboard, battery: 50 }],
        vec![BleBattery { id: "u2".into(), name: "MX Master 3S".into(), battery: 60 }],
    );
    assert_eq!(extra.len(), 2);
    assert_eq!(extra[1].key, "D12233445566");

    let smart_idle = poll_intervals(PowerRuntimeState { mode: PowerMode::Smart, active: false });
    assert_eq!(smart_idle, PollIntervals { output_secs: 2, power_secs: 4, peripheral_secs: 45, battery_secs: 180 });
    assert_eq!(loop_wait_secs(false, true, false, smart_idle), IDLE_BATTERY_WAIT_SECS);
    assert_eq!(loop_wait_secs(false, true, true, smart_idle), 180);
    assert_eq!(loop_wait_secs(true, true, false, smart_idle), 2);
}

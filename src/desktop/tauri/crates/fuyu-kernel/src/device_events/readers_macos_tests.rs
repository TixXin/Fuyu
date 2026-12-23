use std::collections::HashMap;

use super::{
    access_readings, add_access_batteries, bluetooth::ConnectedDevice, classify, hid_reading, merge_peripherals,
    AudioKind, AudioOutput, BleBattery, ClassicBattery, ClassicKind, DeviceThread, HidBattery, Reading, Transport,
};
use crate::device_events::peripherals::{Peripheral, PeripheralKind};

fn output(uid: &str, transport: Transport, has_input: bool) -> AudioOutput {
    AudioOutput {
        uid: uid.into(),
        name: "Device".into(),
        transport,
        has_input,
    }
}

fn profiled(key: &str, name: &str, minor_type: &str, battery: Option<u8>) -> ConnectedDevice {
    ConnectedDevice { key: key.into(), name: name.into(), minor_type: minor_type.into(), battery, logitech_product: None }
}

fn hid(key: &str, name: &str, usage: Option<(i64, i64)>, battery: u8) -> HidBattery {
    HidBattery {
        key: key.into(),
        name: name.into(),
        usage_page: usage.map(|(page, _)| page),
        usage: usage.map(|(_, usage)| usage),
        battery,
    }
}

fn peripheral(device: &str, name: &str, kind: PeripheralKind, battery: Option<u8>) -> Peripheral {
    Peripheral { device: device.into(), name: name.into(), kind, battery, silent_for: None }
}

#[test]
fn bluetooth_and_usb_headsets_are_announced_but_built_in_speakers_are_not() {
    let buds = classify(output("B4-E7-B3-CA-E4-EB:output", Transport::Bluetooth, false));
    assert!(
        buds.as_ref().is_some_and(|o| o.kind == AudioKind::Headphones && o.bluetooth && o.device == "B4E7B3CAE4EB"),
        "{buds:?}"
    );
    let headset = classify(output("AppleUSBAudioEngine:Jabra:1", Transport::Usb, true));
    assert!(
        headset.as_ref().is_some_and(|o| o.kind == AudioKind::Headset && !o.bluetooth && o.device == o.id),
        "{headset:?}"
    );
    assert!(classify(output("AppleUSBAudioEngine:DAC:1", Transport::Usb, false)).is_none());
    assert!(classify(output("BuiltInSpeakerDevice", Transport::Other, false)).is_none());
}

#[test]
fn mice_keyboards_and_trackpads_are_peripherals_but_headphones_are_not() {
    let kind = |minor_type: &str| {
        merge_peripherals(vec![profiled("9A02CB733405", "Magic", minor_type, Some(50))], Vec::new())
            .first()
            .map(|p| p.kind)
    };
    assert_eq!(kind("Mouse"), Some(PeripheralKind::Mouse));
    assert_eq!(kind("Keyboard"), Some(PeripheralKind::Keyboard));
    assert_eq!(kind("Trackpad"), Some(PeripheralKind::Trackpad));
    assert_eq!(kind("Headphones"), None);
    assert_eq!(kind(""), None);
}

#[test]
fn hid_devices_get_their_type_from_the_name_first_then_the_usage() {
    let kind = |name: &str, usage| hid_reading(hid("A483E7123456", name, usage, 50)).kind;
    assert_eq!(kind("Magic Trackpad", Some((1, 2))), Some(PeripheralKind::Trackpad));
    assert_eq!(kind("BT5.0 Mouse", Some((0xFF00, 11))), Some(PeripheralKind::Mouse));
    assert_eq!(kind("MX Master 3", Some((1, 2))), Some(PeripheralKind::Mouse));
    assert_eq!(kind("MX Keys", Some((1, 6))), Some(PeripheralKind::Keyboard));
    assert_eq!(kind("Gamepad", Some((1, 5))), None);
    assert_eq!(kind("Pen", None), None);
}

#[test]
fn system_profiler_wins_and_hid_fills_in_missing_levels_by_address() {
    let merged = merge_peripherals(
        vec![
            profiled("9A02CB733405", "Magic Mouse", "Mouse", Some(77)),
            profiled("D12233445566", "MX Keys", "Keyboard", None),
        ],
        vec![
            hid_reading(hid("9A02CB733405", "Magic Mouse", Some((1, 2)), 10)),
            hid_reading(hid("D12233445566", "MX Keys Mac", Some((1, 6)), 42)),
        ],
    );
    assert_eq!(
        merged,
        vec![
            peripheral("9A02CB733405", "Magic Mouse", PeripheralKind::Mouse, Some(77)),
            peripheral("D12233445566", "MX Keys", PeripheralKind::Keyboard, Some(42)),
        ]
    );
}

#[test]
fn hid_supplies_the_type_when_system_profiler_has_none_and_adds_devices_it_does_not_list() {
    let merged = merge_peripherals(
        vec![
            profiled("A1A2A3A4A5A6", "BT Mouse", "", None),
            profiled("B1B2B3B4B5B6", "Speaker", "Speaker", Some(30)),
        ],
        vec![
            hid_reading(hid("A1A2A3A4A5A6", "BT Mouse", Some((0xFF00, 11)), 55)),
            hid_reading(hid("C1C2C3C4C5C6", "Magic Trackpad", None, 88)),
            hid_reading(hid("D1D2D3D4D5D6", "Stylus", None, 20)),
        ],
    );
    assert_eq!(
        merged,
        vec![
            peripheral("A1A2A3A4A5A6", "BT Mouse", PeripheralKind::Mouse, Some(55)),
            peripheral("C1C2C3C4C5C6", "Magic Trackpad", PeripheralKind::Trackpad, Some(88)),
        ]
    );
}

#[test]
fn readings_without_an_address_match_by_name_and_earlier_readings_win() {
    let late = Reading { key: "A1A2A3A4A5A6".into(), name: "Keys".into(), kind: Some(PeripheralKind::Keyboard), battery: Some(5) };
    let merged = merge_peripherals(
        vec![profiled("E1E2E3E4E5E6", "Logi Mouse", "Mouse", None)],
        vec![
            hid_reading(hid("Logi Mouse", "Logi Mouse", None, 61)),
            hid_reading(hid("A1A2A3A4A5A6", "Keys", Some((1, 6)), 70)),
            late,
        ],
    );
    assert_eq!(
        merged,
        vec![
            peripheral("E1E2E3E4E5E6", "Logi Mouse", PeripheralKind::Mouse, Some(61)),
            peripheral("A1A2A3A4A5A6", "Keys", PeripheralKind::Keyboard, Some(70)),
        ]
    );
}

#[test]
#[ignore = "reads the real devices of the computer it runs on"]
fn probe_this_computer() {
    for output in fuyu_platform::macos::audio_devices::outputs() {
        println!("{output:?}");
    }
    let mut thread = DeviceThread;
    println!("announced: {:?}", super::read_outputs(&mut thread));
    println!("batteries: {:?}", super::read_batteries());
    println!("system_profiler: {:?}", fuyu_platform::macos::bluetooth::connected_devices());
    println!("iokit hid: {:?}", fuyu_platform::macos::hid_battery::connected_batteries());
    println!("bluetooth access: {:?}", fuyu_platform::macos::bluetooth_access::access());
    println!("iobluetooth: {:?}", fuyu_platform::macos::bluetooth_access::classic_batteries());
    println!("corebluetooth: {:?}", fuyu_platform::macos::ble_battery::ble_batteries());
    std::thread::sleep(std::time::Duration::from_secs(8));
    println!("corebluetooth after 8 s: {:?}", fuyu_platform::macos::ble_battery::ble_batteries());
    println!("peripherals: {:?}", super::read_peripherals());
    println!("power: {:?}", super::power_source());
}

fn classic(key: &str, name: &str, kind: ClassicKind, battery: u8) -> ClassicBattery {
    ClassicBattery { key: key.into(), name: name.into(), kind, battery }
}

fn ble(name: &str, battery: u8) -> BleBattery {
    BleBattery { id: format!("UUID-{name}"), name: name.into(), battery }
}

#[test]
fn bluetooth_access_batteries_only_fill_headphones_the_system_did_not_report() {
    let mut batteries = HashMap::from([("B4E7B3CAE4EB".to_string(), 65)]);
    let outputs = vec![
        AudioOutput { uid: "B4-E7-B3-CA-E4-EB:output".into(), name: "AirPods".into(), transport: Transport::Bluetooth, has_input: false },
        AudioOutput { uid: "11-22-33-44-55-66:output".into(), name: "EDIFIER W820NB".into(), transport: Transport::Bluetooth, has_input: false },
        AudioOutput { uid: "AA-BB-CC-DD-EE-FF:output".into(), name: "Soundcore".into(), transport: Transport::Bluetooth, has_input: false },
    ];
    let classic = vec![
        classic("B4E7B3CAE4EB", "AirPods", ClassicKind::Audio, 90),
        classic("112233445566", "EDIFIER W820NB", ClassicKind::Audio, 70),
        classic("998877665544", "MX Keys", ClassicKind::Keyboard, 50),
    ];
    add_access_batteries(&mut batteries, &outputs, classic, vec![ble("Soundcore", 40), ble("Nobody", 10)]);
    assert_eq!(
        batteries,
        HashMap::from([("B4E7B3CAE4EB".to_string(), 65), ("112233445566".to_string(), 70), ("AABBCCDDEEFF".to_string(), 40)])
    );
}

#[test]
fn bluetooth_access_readings_reuse_known_keys_and_drop_unknown_kinds() {
    let earlier = vec![Reading { key: "D12233445566".into(), name: "MX Master 3S".into(), kind: Some(PeripheralKind::Mouse), battery: None }];
    let readings = access_readings(
        &earlier,
        vec![classic("998877665544", "MX Keys", ClassicKind::Keyboard, 50), classic("B4E7B3CAE4EB", "Buds", ClassicKind::Audio, 80)],
        vec![ble("MX Master 3S", 60), ble("Keychron K3 Keyboard", 30), ble("Heart Rate", 90)],
    );
    let summary: Vec<(&str, Option<PeripheralKind>, Option<u8>)> = readings.iter().map(|r| (r.key.as_str(), r.kind, r.battery)).collect();
    assert_eq!(
        summary,
        vec![
            ("998877665544", Some(PeripheralKind::Keyboard), Some(50)),
            ("D12233445566", None, Some(60)),
            ("Keychron K3 Keyboard", Some(PeripheralKind::Keyboard), Some(30)),
            ("Heart Rate", None, Some(90)),
        ]
    );
    let merged = merge_peripherals(Vec::new(), [earlier, readings].concat());
    assert_eq!(merged.iter().filter(|p| p.device == "D12233445566").map(|p| p.battery).collect::<Vec<_>>(), vec![Some(60)]);
    assert!(merged.iter().all(|p| p.name != "Heart Rate"));
}

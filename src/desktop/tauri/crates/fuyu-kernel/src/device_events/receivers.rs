use fuyu_platform::logitech::{self, HidDeviceKind, HidPeripheral};

use super::peripherals::{Peripheral, PeripheralKind};

pub(super) fn add_logitech(found: &mut Vec<Peripheral>, on_bluetooth: &[(String, u16)]) {
    add_receiver_devices(found, logitech::read_peripherals(), on_bluetooth);
}

fn add_receiver_devices(found: &mut Vec<Peripheral>, behind: Vec<HidPeripheral>, on_bluetooth: &[(String, u16)]) {
    let listed: Vec<u16> = on_bluetooth
        .iter()
        .filter(|(device, _)| found.iter().any(|known| &known.device == device && known.battery.is_some()))
        .map(|&(_, product)| product)
        .collect();
    let moved = |item: &HidPeripheral| {
        item.silent_for.is_some()
            && item.bluetooth.iter().any(|product| {
                let same_model = behind.iter().filter(|other| other.bluetooth.contains(product)).count();
                listed.iter().filter(|&known| known == product).count() >= same_model
            })
    };
    let kept: Vec<Peripheral> = behind.iter().filter(|item| !moved(item)).cloned().map(peripheral).collect();
    found.extend(kept);
}

fn peripheral(item: HidPeripheral) -> Peripheral {
    Peripheral {
        device: item.device,
        name: item.name,
        kind: match item.kind {
            HidDeviceKind::Mouse => PeripheralKind::Mouse,
            HidDeviceKind::Keyboard => PeripheralKind::Keyboard,
            HidDeviceKind::Trackpad => PeripheralKind::Trackpad,
        },
        battery: Some(item.battery),
        silent_for: item.silent_for,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const MASTER: u16 = 0xB034;

    fn behind(device: &str, silent_for: Option<u64>, bluetooth: &[u16]) -> HidPeripheral {
        HidPeripheral {
            device: device.into(),
            name: "Wireless Mouse MX Master 3S".into(),
            kind: HidDeviceKind::Mouse,
            battery: 40,
            silent_for: silent_for.map(|minutes| Duration::from_secs(minutes * 60)),
            bluetooth: bluetooth.to_vec(),
        }
    }

    fn listed(over_bluetooth: &[(&str, u16, Option<u8>)], behind: Vec<HidPeripheral>) -> Vec<String> {
        let mut found: Vec<Peripheral> = over_bluetooth
            .iter()
            .map(|&(device, _, battery)| Peripheral { device: device.into(), name: "MX Master 3S".into(), kind: PeripheralKind::Mouse, battery, silent_for: None })
            .collect();
        let products: Vec<(String, u16)> = over_bluetooth.iter().map(|&(device, product, _)| (device.into(), product)).collect();
        add_receiver_devices(&mut found, behind, &products);
        found.into_iter().map(|item| item.device).collect()
    }

    #[test]
    fn a_mouse_switched_from_its_receiver_to_bluetooth_is_listed_once() {
        assert_eq!(listed(&[("bt", MASTER, Some(80))], vec![behind("slot-1", Some(3), &[MASTER])]), ["bt"]);
    }

    #[test]
    fn a_receiver_device_stays_when_it_is_not_surely_the_one_on_bluetooth() {
        let cases = [
            (vec![("bt", MASTER, Some(80))], vec![behind("slot-1", None, &[MASTER])]),
            (vec![("bt", 0xB023, Some(80))], vec![behind("slot-1", Some(3), &[MASTER])]),
            (vec![("bt", MASTER, Some(80))], vec![behind("slot-1", Some(3), &[])]),
            (vec![("bt", MASTER, None)], vec![behind("slot-1", Some(3), &[MASTER])]),
            (vec![], vec![behind("slot-1", Some(3), &[MASTER])]),
        ];
        for (over_bluetooth, behind) in cases {
            assert!(listed(&over_bluetooth, behind).contains(&"slot-1".to_string()));
        }
    }

    #[test]
    fn two_mice_of_one_model_are_told_apart_only_when_both_moved() {
        let pair = || vec![behind("slot-1", Some(3), &[MASTER]), behind("slot-2", Some(3), &[MASTER])];
        assert_eq!(listed(&[("bt", MASTER, Some(80))], pair()), ["bt", "slot-1", "slot-2"]);
        assert_eq!(listed(&[("bt", MASTER, Some(80)), ("bt2", MASTER, Some(70))], pair()), ["bt", "bt2"]);
    }

    #[test]
    fn a_battery_read_earlier_is_listed_with_its_rough_age() {
        let age = |silent_for: Option<u64>| {
            let mut found = Vec::new();
            add_receiver_devices(&mut found, vec![behind("slot-1", silent_for, &[])], &[]);
            let list = crate::device_events::batteries::collect(&[], &std::collections::HashMap::new(), &found);
            serde_json::to_value(&list).expect("serializes")[0]["lastSeenMinutes"].as_u64()
        };
        let ages: Vec<Option<u64>> = [None, Some(2), Some(17), Some(59), Some(60), Some(179)].into_iter().map(age).collect();
        assert_eq!(ages, [None, Some(0), Some(15), Some(55), Some(60), Some(120)]);
    }
}

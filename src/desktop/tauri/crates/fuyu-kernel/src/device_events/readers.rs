use std::{collections::HashMap, sync::Arc};

use windows::core::GUID;

use fuyu_platform::win32::{
    audio::{AudioDevices, EndpointEpochs, EndpointNotificationSubscription},
    audio_outputs,
    ble_battery::{self, BleDevice},
    com::ComApartment,
    devnode::{self, BluetoothNode},
    power,
};

use super::{
    batteries::{
        address_in_instance_id, bluetooth_address, is_device_root, kind_from_hid, logitech_product_in_instance_id, merge_peripherals,
    },
    peripherals::{kind_from_appearance, Peripheral, PeripheralKind},
    tracker::{Output, OutputCache},
};

pub(super) struct DeviceThread {
    outputs: OutputCache,
    epochs: Option<Arc<EndpointEpochs>>,
    subscription: Option<EndpointNotificationSubscription>,
    devices: Option<AudioDevices>,
    _apartment: ComApartment,
}

pub(super) fn start_thread() -> Option<DeviceThread> {
    let apartment = ComApartment::multithreaded().ok()?;
    let devices = AudioDevices::open().ok();
    let (subscription, epochs) = match devices.as_ref().and_then(|dev| dev.subscribe_endpoints().ok()) {
        Some((sub, ep)) => (Some(sub), Some(ep)),
        None => (None, None),
    };
    Some(DeviceThread {
        outputs: OutputCache::default(),
        epochs,
        subscription,
        devices,
        _apartment: apartment,
    })
}

pub(super) fn read_outputs(thread: &mut DeviceThread) -> Option<Vec<Output>> {
    let DeviceThread { outputs, epochs, subscription, devices, .. } = thread;
    let epoch = subscription.as_ref().and(epochs.as_ref()).map(|epochs| epochs.topology_epoch());
    outputs.read(epoch, || query_outputs(devices.as_ref()))
}

fn query_outputs(devices: Option<&AudioDevices>) -> Option<Vec<Output>> {
    let result = match devices {
        Some(existing) => audio_outputs::active_outputs_from(existing),
        None => audio_outputs::active_outputs(),
    };
    let outputs = result
        .ok()?
        .into_iter()
        .filter_map(|info| {
            let device = devnode::container_id(&format!(r"SWD\MMDEVAPI\{}", info.id))
                .map(|guid| format!("{guid:?}"));
            Output::classify(info.id, info.name, info.form_factor, &info.enumerator, device)
        })
        .collect();
    Some(outputs)
}

pub(super) fn read_batteries() -> HashMap<String, u8> {
    let mut found = HashMap::new();
    for node in devnode::bluetooth_nodes() {
        if let Some(level) = node.battery {
            found.entry(format!("{:?}", node.container)).or_insert(level);
        }
    }
    found
}

struct Survey {
    nodes: Vec<BluetoothNode>,
    hid: Vec<(GUID, GUID)>,
}

impl Survey {
    fn take() -> Self {
        Self { nodes: devnode::bluetooth_nodes(), hid: devnode::hid_classes() }
    }

    fn hid_kind(&self, container: GUID, name: &str) -> Option<PeripheralKind> {
        let (keyboard, mouse) = devnode::container_hid_flags(&self.hid, container)?;
        kind_from_hid(name, keyboard, mouse)
    }

    fn address(&self, container: GUID) -> Option<String> {
        let mut nodes = self.nodes.iter().filter(|node| node.container == container);
        nodes.clone().find_map(|node| node.address.as_deref().and_then(bluetooth_address))
            .or_else(|| nodes.find_map(|node| address_in_instance_id(&node.instance_id)))
    }

    fn container(&self, address: &str) -> Option<GUID> {
        self.nodes.iter().find(|node| self.address(node.container).as_deref() == Some(address)).map(|node| node.container)
    }

    fn name(&self, container: GUID) -> Option<String> {
        let mut nodes = self.nodes.iter().filter(|node| node.container == container);
        nodes.clone().find(|node| is_device_root(&node.instance_id)).and_then(|node| node.name.clone())
            .or_else(|| nodes.find_map(|node| node.name.clone()))
    }

    fn system_peripherals(&self) -> Vec<Peripheral> {
        let mut found: Vec<Peripheral> = Vec::new();
        for node in &self.nodes {
            let Some(battery) = node.battery else { continue };
            let Some(device) = self.address(node.container) else { continue };
            if found.iter().any(|known| known.device == device) {
                continue;
            }
            let name = self.name(node.container).unwrap_or_else(|| device.clone());
            let Some(kind) = self.hid_kind(node.container, &name) else { continue };
            found.push(Peripheral { device, name, kind, battery: Some(battery), silent_for: None });
        }
        found
    }

    fn logitech_products(&self, connected: &[BleDevice]) -> Vec<(String, u16)> {
        connected
            .iter()
            .filter_map(|device| {
                let ids = self.nodes.iter().map(|node| node.instance_id.as_str());
                let mut own = ids.filter(|id| address_in_instance_id(id).as_deref() == Some(device.address.as_str()));
                own.find_map(logitech_product_in_instance_id).map(|product| (device.address.clone(), product))
            })
            .collect()
    }

    fn gatt_peripherals(&self, devices: Vec<BleDevice>) -> Vec<Peripheral> {
        devices
            .into_iter()
            .filter_map(|device| {
                let kind = kind_from_appearance(device.appearance).or_else(|| {
                    self.container(&device.address).and_then(|container| self.hid_kind(container, &device.name))
                })?;
                Some(Peripheral { device: device.address, name: device.name, kind, battery: Some(device.battery), silent_for: None })
            })
            .collect()
    }
}

pub(super) fn read_peripherals() -> Vec<Peripheral> {
    let _apartment = ComApartment::multithreaded().ok();
    let gatt = ble_battery::connected_devices();
    let survey = Survey::take();
    let on_bluetooth = survey.logitech_products(&gatt);
    let mut found = merge_peripherals(survey.system_peripherals(), survey.gatt_peripherals(gatt));
    super::receivers::add_logitech(&mut found, &on_bluetooth);
    found
}

pub(super) fn power_source() -> (Option<bool>, Option<u8>) {
    let source = power::power_source();
    (source.map(|s| s.plugged_in), source.and_then(|s| s.battery))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "reads the real devices of the computer it runs on"]
    fn probe_this_computer() {
        let mut thread = start_thread().expect("com");
        println!("== audio outputs");
        for info in audio_outputs::active_outputs().expect("outputs") {
            let container = devnode::container_id(&format!(r"SWD\MMDEVAPI\{}", info.id));
            println!("{} | form factor {} | {} | {:?}", info.name, info.form_factor, info.enumerator, container);
        }
        let outputs = read_outputs(&mut thread).expect("outputs");
        println!("announced: {outputs:?}");
        let survey = Survey::take();
        println!("== device node batteries");
        for node in survey.nodes.iter().filter(|node| node.battery.is_some()) {
            println!(
                "{:?}% | {} | address {:?} / {:?} | name {:?} | container {:?}",
                node.battery, node.instance_id, node.address, survey.address(node.container), node.name, node.container
            );
        }
        println!("== HID classes by container");
        for (container, class) in &survey.hid {
            println!("{container:?} | {class:?}");
        }
        println!("== BLE devices with a battery");
        let gatt = ble_battery::connected_devices();
        for device in &gatt {
            println!(
                "{} | {} | appearance {:#06X} | {}% | container {:?}",
                device.address, device.name, device.appearance, device.battery, survey.container(&device.address)
            );
        }
        let peripherals = merge_peripherals(survey.system_peripherals(), survey.gatt_peripherals(gatt));
        println!("== peripherals: {peripherals:?}");
        println!("== list: {:?}", crate::device_events::batteries::collect(&outputs, &read_batteries(), &peripherals));
        println!("== power: {:?}", power::power_source());
    }
}

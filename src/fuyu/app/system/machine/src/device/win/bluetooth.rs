use std::collections::HashMap;

use app_system_base::{OsResultExt, Result};
use windows::{
    Devices::{
        Bluetooth::{
            BluetoothCacheMode, BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice,
            GenericAttributeProfile::{
                GattCharacteristicUuids, GattCommunicationStatus, GattDeviceService,
                GattServiceUuids,
            },
        },
        Enumeration::DeviceInformation,
    },
    Storage::Streams::DataReader,
    Win32::{
        Devices::{
            DeviceAndDriverInstallation::{
                DIGCF_ALLCLASSES, DIGCF_PRESENT, HDEVINFO, SP_DEVINFO_DATA,
                SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
                SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW,
            },
            Properties::{DEVPROP_TYPE_BYTE, DEVPROPTYPE},
        },
        Foundation::DEVPROPKEY,
    },
    core::{GUID, PCWSTR, w},
};

use super::super::{
    Found,
    rule::{address_in, kind_of_appearance, kind_of_class},
};

const CHARGE: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};
const ENUMERATORS: [PCWSTR; 3] = [w!("BTHENUM"), w!("BTHLE"), w!("BTHLEDEVICE")];

pub(super) fn connected() -> Result<Vec<Found>> {
    let charges = charges();
    let mut found = classic(&charges).os()?;
    found.extend(low_energy(&charges).os()?);
    Ok(found)
}

fn classic(charges: &HashMap<String, u8>) -> windows::core::Result<Vec<Found>> {
    let selector = BluetoothDevice::GetDeviceSelectorFromConnectionStatus(
        BluetoothConnectionStatus::Connected,
    )?;
    let mut found = Vec::new();
    for info in DeviceInformation::FindAllAsyncAqsFilter(&selector)?.join()? {
        let Ok(device) = BluetoothDevice::FromIdAsync(&info.Id()?).and_then(|asked| asked.join())
        else {
            continue;
        };
        let key = format!("{:012x}", device.BluetoothAddress()?);
        found.push(Found {
            name: info.Name()?.to_string(),
            kind: kind_of_class(device.ClassOfDevice()?.RawValue()?),
            percent: charges.get(&key).copied(),
            key,
            ..Found::default()
        });
        let _ = device.Close();
    }
    Ok(found)
}

fn low_energy(charges: &HashMap<String, u8>) -> windows::core::Result<Vec<Found>> {
    let selector = BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(
        BluetoothConnectionStatus::Connected,
    )?;
    let mut found = Vec::new();
    for info in DeviceInformation::FindAllAsyncAqsFilter(&selector)?.join()? {
        let Ok(device) = BluetoothLEDevice::FromIdAsync(&info.Id()?).and_then(|asked| asked.join())
        else {
            continue;
        };
        let key = format!("{:012x}", device.BluetoothAddress()?);
        let look = device.Appearance()?;
        found.push(Found {
            name: info.Name()?.to_string(),
            kind: kind_of_appearance(look.Category()?, look.SubCategory()?),
            percent: charges.get(&key).copied().or_else(|| asked_charge(&device)),
            key,
            ..Found::default()
        });
        let _ = device.Close();
    }
    Ok(found)
}

fn asked_charge(device: &BluetoothLEDevice) -> Option<u8> {
    let services = device
        .GetGattServicesForUuidWithCacheModeAsync(
            GattServiceUuids::Battery().ok()?,
            BluetoothCacheMode::Uncached,
        )
        .and_then(|asked| asked.join())
        .ok()?;
    if services.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let service = services.Services().ok()?.into_iter().next()?;
    let level = level_of(&service);
    let _ = service.Close();
    level
}

fn level_of(service: &GattDeviceService) -> Option<u8> {
    let asked = service
        .GetCharacteristicsForUuidWithCacheModeAsync(
            GattCharacteristicUuids::BatteryLevel().ok()?,
            BluetoothCacheMode::Uncached,
        )
        .and_then(|asked| asked.join())
        .ok()?;
    if asked.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let level = asked.Characteristics().ok()?.into_iter().next()?;
    let read = level
        .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
        .and_then(|asked| asked.join())
        .ok()?;
    if read.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let value = read.Value().ok()?;
    DataReader::FromBuffer(&value).ok()?.ReadByte().ok()
}

struct Nodes(HDEVINFO);

impl Nodes {
    fn charge(&self, node: &SP_DEVINFO_DATA) -> Option<u8> {
        let mut kind = DEVPROPTYPE::default();
        let mut value = [0u8; 1];
        unsafe {
            SetupDiGetDevicePropertyW(
                self.0,
                node,
                &CHARGE,
                &mut kind,
                Some(&mut value),
                None,
                0,
            )
        }
        .ok()?;
        (kind == DEVPROP_TYPE_BYTE && value[0] <= 100).then_some(value[0])
    }

    fn address(&self, node: &SP_DEVINFO_DATA) -> Option<String> {
        let mut text = [0u16; 400];
        unsafe { SetupDiGetDeviceInstanceIdW(self.0, node, Some(&mut text), None) }.ok()?;
        let end = text.iter().position(|unit| *unit == 0).unwrap_or(text.len());
        address_in(&String::from_utf16_lossy(&text[..end]))
    }
}

impl Drop for Nodes {
    fn drop(&mut self) {
        let _ = unsafe { SetupDiDestroyDeviceInfoList(self.0) };
    }
}

fn charges() -> HashMap<String, u8> {
    let mut charges = HashMap::new();
    for enumerator in ENUMERATORS {
        let Ok(set) = (unsafe {
            SetupDiGetClassDevsW(None, enumerator, None, DIGCF_ALLCLASSES | DIGCF_PRESENT)
        }) else {
            continue;
        };
        let set = Nodes(set);
        for index in 0.. {
            let mut node = SP_DEVINFO_DATA {
                cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            if unsafe { SetupDiEnumDeviceInfo(set.0, index, &mut node) }.is_err() {
                break;
            }
            if let Some(percent) = set.charge(&node)
                && let Some(address) = set.address(&node)
            {
                charges.insert(address, percent);
            }
        }
    }
    charges
}

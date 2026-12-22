use std::{ffi::c_void, ptr::NonNull};

use objc2_core_audio::{
    kAudioDevicePropertyDeviceIsRunningSomewhere, kAudioDevicePropertyDeviceUID, kAudioDevicePropertyStreams,
    kAudioHardwarePropertyProcessObjectList, kAudioProcessPropertyIsRunningInput, kAudioProcessPropertyIsRunningOutput,
    kAudioProcessPropertyPID, kAudioDevicePropertyTransportType,
    kAudioDeviceTransportTypeBluetooth, kAudioDeviceTransportTypeBluetoothLE, kAudioDeviceTransportTypeUSB,
    kAudioHardwarePropertyDefaultInputDevice, kAudioHardwarePropertyDevices, kAudioObjectPropertyElementMain, kAudioObjectPropertyName, kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyScopeInput, kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject, AudioObjectGetPropertyData,
    AudioObjectGetPropertyDataSize, AudioObjectID, AudioObjectPropertyAddress,
};
use objc2_core_foundation::{CFRetained, CFString};

use super::audio::read;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Bluetooth,
    Usb,
    Other,
}

impl Transport {
    pub fn from_code(code: u32) -> Self {
        if code == kAudioDeviceTransportTypeBluetooth || code == kAudioDeviceTransportTypeBluetoothLE {
            Self::Bluetooth
        } else if code == kAudioDeviceTransportTypeUSB {
            Self::Usb
        } else {
            Self::Other
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioOutput {
    pub uid: String,
    pub name: String,
    pub transport: Transport,
    pub has_input: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioOutputDetail {
    pub id: AudioObjectID,
    pub uid: String,
    pub name: String,
    pub transport_code: u32,
    pub has_input: bool,
}

fn address(selector: u32, scope: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { mSelector: selector, mScope: scope, mElement: kAudioObjectPropertyElementMain }
}

fn data_size(object: AudioObjectID, selector: u32, scope: u32) -> Option<u32> {
    let mut address = address(selector, scope);
    let mut size: u32 = 0;
    let status = unsafe { AudioObjectGetPropertyDataSize(object, NonNull::from(&mut address), 0, std::ptr::null(), NonNull::from(&mut size)) };
    (status == 0).then_some(size)
}

fn system_list(selector: u32) -> Option<Vec<AudioObjectID>> {
    let system = AudioObjectID::try_from(kAudioObjectSystemObject).ok()?;
    let item = std::mem::size_of::<AudioObjectID>();
    let reported = data_size(system, selector, kAudioObjectPropertyScopeGlobal)?;
    let mut ids: Vec<AudioObjectID> = vec![0; reported as usize / item];
    if ids.is_empty() {
        return Some(ids);
    }
    let capacity = (ids.len() * item) as u32;
    let mut size = capacity;
    let buffer = NonNull::new(ids.as_mut_ptr().cast::<c_void>())?;
    let mut address = address(selector, kAudioObjectPropertyScopeGlobal);
    let status = unsafe { AudioObjectGetPropertyData(system, NonNull::from(&mut address), 0, std::ptr::null(), NonNull::from(&mut size), buffer) };
    if status != 0 {
        return None;
    }
    ids.truncate((size as usize).min(capacity as usize) / item);
    Some(ids)
}

fn devices() -> Vec<AudioObjectID> {
    system_list(kAudioHardwarePropertyDevices).unwrap_or_default()
}

fn global_u32(object: AudioObjectID, selector: u32) -> Option<u32> {
    read::<u32>(object, selector, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain)
}

pub fn recording_pids() -> Option<Vec<i32>> {
    let processes = system_list(kAudioHardwarePropertyProcessObjectList)?;
    Some(
        processes
            .into_iter()
            .filter(|&process| global_u32(process, kAudioProcessPropertyIsRunningInput).is_some_and(|running| running != 0))
            .filter_map(|process| read::<i32>(process, kAudioProcessPropertyPID, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain))
            .filter(|&pid| pid > 0)
            .collect(),
    )
}

pub fn playing_pids() -> Option<Vec<i32>> {
    let processes = system_list(kAudioHardwarePropertyProcessObjectList)?;
    Some(
        processes
            .into_iter()
            .filter(|&process| global_u32(process, kAudioProcessPropertyIsRunningOutput).is_some_and(|running| running != 0))
            .filter_map(|process| read::<i32>(process, kAudioProcessPropertyPID, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain))
            .filter(|&pid| pid > 0)
            .collect(),
    )
}

pub(super) fn default_input_uid() -> Option<String> {
    let system = AudioObjectID::try_from(kAudioObjectSystemObject).ok()?;
    let device = global_u32(system, kAudioHardwarePropertyDefaultInputDevice).filter(|&device| device != 0)?;
    text(device, kAudioDevicePropertyDeviceUID)
}

pub(super) fn has_input(uid: &str) -> bool {
    devices().into_iter().any(|device| has_streams(device, kAudioObjectPropertyScopeInput) && text(device, kAudioDevicePropertyDeviceUID).is_some_and(|found| found == uid))
}

pub fn any_input_running() -> bool {
    devices().into_iter().any(|device| {
        has_streams(device, kAudioObjectPropertyScopeInput) && global_u32(device, kAudioDevicePropertyDeviceIsRunningSomewhere).is_some_and(|running| running != 0)
    })
}

pub fn is_output_running(device: AudioObjectID) -> bool {
    global_u32(device, kAudioDevicePropertyDeviceIsRunningSomewhere).is_none_or(|running| running != 0)
}

fn has_streams(device: AudioObjectID, scope: u32) -> bool {
    data_size(device, kAudioDevicePropertyStreams, scope).is_some_and(|size| size > 0)
}

fn text(device: AudioObjectID, selector: u32) -> Option<String> {
    let raw = read::<Option<NonNull<CFString>>>(device, selector, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain)??;
    let value = unsafe { CFRetained::from_raw(raw) };
    Some(value.to_string())
}

pub fn output_details() -> Vec<AudioOutputDetail> {
    devices()
        .into_iter()
        .filter(|&device| has_streams(device, kAudioObjectPropertyScopeOutput))
        .filter_map(|device| {
            let uid = text(device, kAudioDevicePropertyDeviceUID)?;
            let name = text(device, kAudioObjectPropertyName).unwrap_or_else(|| uid.clone());
            let transport_code = global_u32(device, kAudioDevicePropertyTransportType).unwrap_or(0);
            Some(AudioOutputDetail {
                id: device,
                uid,
                name,
                transport_code,
                has_input: has_streams(device, kAudioObjectPropertyScopeInput),
            })
        })
        .collect()
}

pub fn outputs() -> Vec<AudioOutput> {
    output_details()
        .into_iter()
        .map(|detail| AudioOutput {
            uid: detail.uid,
            name: detail.name,
            transport: Transport::from_code(detail.transport_code),
            has_input: detail.has_input,
        })
        .collect()
}

pub fn set_default_output_by_uid(uid: &str) -> bool {
    if uid.is_empty() {
        return false;
    }
    output_details()
        .into_iter()
        .find(|detail| detail.uid == uid)
        .is_some_and(|detail| super::audio::set_default_output(detail.id))
}

#[cfg(test)]
mod tests {
    use super::{default_input_uid, has_input, outputs, Transport};

    #[test]
    fn the_default_microphone_is_found_and_an_unknown_one_is_not() {
        if let Some(uid) = default_input_uid() {
            assert!(has_input(&uid), "{uid}");
        }
        assert!(!has_input("fuyu-no-such-microphone"));
    }

    #[test]
    fn output_devices_have_a_uid_and_a_name() {
        for output in outputs() {
            assert!(!output.uid.is_empty() && !output.name.is_empty(), "{output:?}");
        }
        assert_eq!(Transport::from_code(0x626c_7565), Transport::Bluetooth);
        assert_eq!(Transport::from_code(0x7573_6220), Transport::Usb);
        assert_eq!(Transport::from_code(0x626c_746e), Transport::Other);
    }
}

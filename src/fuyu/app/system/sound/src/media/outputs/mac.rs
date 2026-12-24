use std::{ffi::c_void, ptr::NonNull};

use app_system_base::{Error, Result};
use objc2::{
    msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
};
use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID,
    AudioObjectPropertyAddress, kAudioHardwarePropertyProcessObjectList,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject,
    kAudioProcessPropertyIsRunningOutput, kAudioProcessPropertyPID,
};
use objc2_foundation::NSString;

use super::{Output, Program};

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

unsafe extern "C" {
    fn responsibility_get_pid_responsible_for_pid(pid: i32) -> i32;
}

const HEARD: f32 = 1.0;

fn address(selector: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
}

fn number<T: Copy + Default>(object: AudioObjectID, selector: u32) -> Option<T> {
    let mut at = address(selector);
    let mut value = T::default();
    let mut size = size_of::<T>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut at),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast::<c_void>(),
        )
    };
    (status == 0).then_some(value)
}

fn processes() -> Option<Vec<AudioObjectID>> {
    let system = kAudioObjectSystemObject as AudioObjectID;
    let mut at = address(kAudioHardwarePropertyProcessObjectList);
    let mut size = 0u32;
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            system,
            NonNull::from(&mut at),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
        )
    };
    if status != 0 {
        return None;
    }
    let mut all = vec![AudioObjectID::default(); size as usize / size_of::<AudioObjectID>()];
    let Some(buffer) = NonNull::new(all.as_mut_ptr()).filter(|_| !all.is_empty()) else {
        return Some(all);
    };
    let status = unsafe {
        AudioObjectGetPropertyData(
            system,
            NonNull::from(&mut at),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            buffer.cast::<c_void>(),
        )
    };
    if status != 0 {
        return None;
    }
    all.truncate(size as usize / size_of::<AudioObjectID>());
    Some(all)
}

fn main_programs() -> Result<Vec<i32>> {
    let all = processes().ok_or_else(|| Error::unsupported("this system does not tell"))?;
    let mut found: Vec<i32> = all
        .into_iter()
        .filter(|process| {
            number::<u32>(*process, kAudioProcessPropertyIsRunningOutput)
                .is_some_and(|running| running != 0)
        })
        .filter_map(|process| number::<i32>(process, kAudioProcessPropertyPID))
        .filter(|pid| *pid > 0)
        .map(|pid| {
            let main = unsafe { responsibility_get_pid_responsible_for_pid(pid) };
            if main > 0 { main } else { pid }
        })
        .collect();
    found.sort_unstable();
    found.dedup();
    Ok(found)
}

fn bundle(pid: i32) -> Option<String> {
    autoreleasepool(|_| {
        let class = AnyClass::get(c"NSRunningApplication")?;
        let app: Option<Retained<AnyObject>> =
            unsafe { msg_send![class, runningApplicationWithProcessIdentifier: pid] };
        let id: Option<Retained<NSString>> = unsafe { msg_send![&*app?, bundleIdentifier] };
        Some(id?.to_string()).filter(|id| !id.is_empty())
    })
}

pub(super) fn outputs() -> Result<Vec<Output>> {
    let found = main_programs()?.into_iter().map(|pid| Output {
        pid: pid.unsigned_abs(),
        active: true,
        peak: HEARD,
    });
    Ok(found.collect())
}

pub(super) fn programs() -> Result<Vec<Program>> {
    let found = main_programs()?.into_iter().filter_map(|pid| {
        Some(Program {
            pid: pid.unsigned_abs(),
            parent: 0,
            name: bundle(pid)?,
        })
    });
    Ok(found.collect())
}

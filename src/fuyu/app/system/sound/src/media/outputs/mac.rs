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

fn responsible_pid(pid: i32) -> i32 {
    let main = unsafe { responsibility_get_pid_responsible_for_pid(pid) };
    if main > 0 { main } else { pid }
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
    let mut reported = 0u32;
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            system,
            NonNull::from(&mut at),
            0,
            std::ptr::null(),
            NonNull::from(&mut reported),
        )
    };
    if status != 0 {
        return None;
    }
    let item = size_of::<AudioObjectID>();
    let mut all = vec![AudioObjectID::default(); reported as usize / item];
    let Some(buffer) = NonNull::new(all.as_mut_ptr()).filter(|_| !all.is_empty()) else {
        return Some(all);
    };
    let capacity = (all.len() * item) as u32;
    let mut size = capacity;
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
    all.truncate((size as usize).min(capacity as usize) / item);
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
        .map(responsible_pid)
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

fn matches_sounding(
    target_pid: Option<i32>,
    targets: &[&str],
    running_pids: &[i32],
    mut bundle_of: impl FnMut(i32) -> Option<String>,
) -> bool {
    if running_pids.is_empty() {
        return false;
    }
    if target_pid.is_some_and(|pid| running_pids.contains(&pid)) {
        return true;
    }
    let wanted: Vec<&str> = targets
        .iter()
        .copied()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    if wanted.is_empty() {
        return false;
    }
    running_pids.iter().any(|&pid| {
        bundle_of(pid).is_some_and(|name| {
            wanted
                .iter()
                .any(|target| name.eq_ignore_ascii_case(target))
        })
    })
}

pub(super) fn is_app_sounding(pid: Option<i32>, app: &str, bundle_id: &str) -> bool {
    let Ok(running_pids) = main_programs() else {
        return false;
    };
    let target_pid = pid.filter(|&pid| pid > 0).map(responsible_pid);
    matches_sounding(target_pid, &[app, bundle_id], &running_pids, bundle)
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

#[cfg(test)]
mod tests {
    use super::matches_sounding;

    #[test]
    fn sounding_matches_by_pid_or_bundle_and_ignores_other_apps() {
        assert!(matches_sounding(
            Some(321),
            &["com.soda.music"],
            &[321],
            |_| panic!("pid match skips bundle lookup"),
        ));
        assert!(matches_sounding(
            Some(100),
            &["com.soda.music", ""],
            &[321],
            |pid| (pid == 321).then(|| "com.Soda.Music".to_owned()),
        ));
        assert!(!matches_sounding(
            Some(100),
            &["com.apple.Music"],
            &[321],
            |pid| (pid == 321).then(|| "com.soda.music".to_owned()),
        ));
        assert!(!matches_sounding(None, &["", ""], &[321], |_| {
            Some("com.soda.music".to_owned())
        }));
        assert!(!matches_sounding(Some(321), &["com.soda.music"], &[], |_| {
            None
        }));
    }
}

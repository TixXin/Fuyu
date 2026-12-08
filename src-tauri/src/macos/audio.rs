use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

use objc2_core_audio::{
    kAudioDevicePropertyMute, kAudioDevicePropertyVolumeScalar, kAudioHardwarePropertyDefaultOutputDevice,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeOutput,
    kAudioObjectSystemObject, AudioObjectAddPropertyListener, AudioObjectGetPropertyData, AudioObjectID,
    AudioObjectPropertyAddress, AudioObjectRemovePropertyListener, AudioObjectSetPropertyData,
};

const LEFT: u32 = 1;
const RIGHT: u32 = 2;

pub(crate) struct DefaultOutputSubscription {
    system: AudioObjectID,
    address: AudioObjectPropertyAddress,
    raw_epoch: *const AtomicU64,
}

unsafe impl Send for DefaultOutputSubscription {}

impl Drop for DefaultOutputSubscription {
    fn drop(&mut self) {
        let mut address = self.address;
        unsafe {
            let _ = AudioObjectRemovePropertyListener(
                self.system,
                NonNull::from(&mut address),
                Some(default_output_callback),
                self.raw_epoch.cast_mut().cast::<c_void>(),
            );
            drop(Arc::from_raw(self.raw_epoch));
        }
    }
}

unsafe extern "C-unwind" fn default_output_callback(
    _object: AudioObjectID,
    _addresses_count: u32,
    _addresses: NonNull<AudioObjectPropertyAddress>,
    client_data: *mut c_void,
) -> i32 {
    if !client_data.is_null() {
        let epoch = unsafe { &*(client_data as *const AtomicU64) };
        epoch.fetch_add(1, Ordering::SeqCst);
    }
    0
}

pub(crate) fn subscribe_default_output() -> Option<(DefaultOutputSubscription, Arc<AtomicU64>)> {
    let system = AudioObjectID::try_from(kAudioObjectSystemObject).ok()?;
    let epoch = Arc::new(AtomicU64::new(0));
    let raw_epoch = Arc::into_raw(Arc::clone(&epoch));
    let mut address = AudioObjectPropertyAddress {
        mSelector: kAudioHardwarePropertyDefaultOutputDevice,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let status = unsafe {
        AudioObjectAddPropertyListener(
            system,
            NonNull::from(&mut address),
            Some(default_output_callback),
            raw_epoch.cast_mut().cast::<c_void>(),
        )
    };
    if status != 0 {
        unsafe { drop(Arc::from_raw(raw_epoch)) };
        return None;
    }
    Some((DefaultOutputSubscription { system, address, raw_epoch }, epoch))
}

struct VolumeListenerContext {
    device: AudioObjectID,
    on_change: Box<dyn Fn(u32, bool) + Send + Sync>,
}

pub(crate) struct VolumeSubscription {
    device: AudioObjectID,
    addresses: Vec<AudioObjectPropertyAddress>,
    context: *mut VolumeListenerContext,
}

unsafe impl Send for VolumeSubscription {}

impl Drop for VolumeSubscription {
    fn drop(&mut self) {
        for address in &self.addresses {
            let mut address = *address;
            unsafe {
                let _ = AudioObjectRemovePropertyListener(
                    self.device,
                    NonNull::from(&mut address),
                    Some(volume_callback),
                    self.context.cast::<c_void>(),
                );
            }
        }
        unsafe { drop(Box::from_raw(self.context)) };
    }
}

unsafe extern "C-unwind" fn volume_callback(
    _object: AudioObjectID,
    _addresses_count: u32,
    _addresses: NonNull<AudioObjectPropertyAddress>,
    client_data: *mut c_void,
) -> i32 {
    if !client_data.is_null() {
        let context = unsafe { &*(client_data as *const VolumeListenerContext) };
        if let Some(level) = volume(context.device) {
            let percent = (level.clamp(0.0, 1.0) * 100.0).round() as u32;
            (context.on_change)(percent, muted(context.device));
        }
    }
    0
}

pub(crate) fn subscribe_volume<F>(device: AudioObjectID, on_change: F) -> Option<VolumeSubscription>
where
    F: Fn(u32, bool) + Send + Sync + 'static,
{
    let candidates = [
        AudioObjectPropertyAddress {
            mSelector: kAudioDevicePropertyVolumeScalar,
            mScope: kAudioObjectPropertyScopeOutput,
            mElement: kAudioObjectPropertyElementMain,
        },
        AudioObjectPropertyAddress {
            mSelector: kAudioDevicePropertyVolumeScalar,
            mScope: kAudioObjectPropertyScopeOutput,
            mElement: LEFT,
        },
        AudioObjectPropertyAddress {
            mSelector: kAudioDevicePropertyVolumeScalar,
            mScope: kAudioObjectPropertyScopeOutput,
            mElement: RIGHT,
        },
        AudioObjectPropertyAddress {
            mSelector: kAudioDevicePropertyMute,
            mScope: kAudioObjectPropertyScopeOutput,
            mElement: kAudioObjectPropertyElementMain,
        },
    ];
    let context = Box::into_raw(Box::new(VolumeListenerContext {
        device,
        on_change: Box::new(on_change),
    }));
    let mut addresses = Vec::new();
    for mut address in candidates {
        let status = unsafe {
            AudioObjectAddPropertyListener(
                device,
                NonNull::from(&mut address),
                Some(volume_callback),
                context.cast::<c_void>(),
            )
        };
        if status == 0 {
            addresses.push(address);
        }
    }
    if addresses.is_empty() {
        unsafe { drop(Box::from_raw(context)) };
        return None;
    }
    Some(VolumeSubscription { device, addresses, context })
}

pub(super) fn read<T: Copy + Default>(object: AudioObjectID, selector: u32, scope: u32, element: u32) -> Option<T> {
    let mut address = AudioObjectPropertyAddress { mSelector: selector, mScope: scope, mElement: element };
    let mut value = T::default();
    let mut size = u32::try_from(std::mem::size_of::<T>()).ok()?;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast::<c_void>(),
        )
    };
    (status == 0).then_some(value)
}

pub(crate) fn default_output() -> Option<AudioObjectID> {
    let system = AudioObjectID::try_from(kAudioObjectSystemObject).ok()?;
    read::<AudioObjectID>(system, kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain)
        .filter(|&device| device != 0)
}

pub(crate) fn volume(device: AudioObjectID) -> Option<f32> {
    let channel = |element| read::<f32>(device, kAudioDevicePropertyVolumeScalar, kAudioObjectPropertyScopeOutput, element);
    channel(kAudioObjectPropertyElementMain).or_else(|| match (channel(LEFT), channel(RIGHT)) {
        (Some(left), Some(right)) => Some((left + right) / 2.0),
        (one, other) => one.or(other),
    })
}

pub(crate) fn muted(device: AudioObjectID) -> bool {
    read::<u32>(device, kAudioDevicePropertyMute, kAudioObjectPropertyScopeOutput, kAudioObjectPropertyElementMain)
        .is_some_and(|mute| mute != 0)
}

fn write_volume(device: AudioObjectID, element: u32, level: f32) -> bool {
    let mut address = AudioObjectPropertyAddress { mSelector: kAudioDevicePropertyVolumeScalar, mScope: kAudioObjectPropertyScopeOutput, mElement: element };
    let size = u32::try_from(std::mem::size_of::<f32>()).unwrap_or(4);
    let status = unsafe { AudioObjectSetPropertyData(device, NonNull::from(&mut address), 0, std::ptr::null(), size, NonNull::from(&level).cast::<c_void>()) };
    status == 0
}

pub(crate) fn set_volume(device: AudioObjectID, level: f32) -> bool {
    write_volume(device, kAudioObjectPropertyElementMain, level) || [LEFT, RIGHT].into_iter().map(|channel| write_volume(device, channel, level)).fold(false, |any, done| any | done)
}

pub(crate) fn set_muted(device: AudioObjectID, muted: bool) -> bool {
    let value: u32 = u32::from(muted);
    let mut address = AudioObjectPropertyAddress {
        mSelector: kAudioDevicePropertyMute,
        mScope: kAudioObjectPropertyScopeOutput,
        mElement: kAudioObjectPropertyElementMain,
    };
    let size = u32::try_from(std::mem::size_of::<u32>()).unwrap_or(4);
    let status = unsafe {
        AudioObjectSetPropertyData(
            device,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            size,
            NonNull::from(&value).cast::<c_void>(),
        )
    };
    status == 0
}

pub(crate) fn set_default_output(device: AudioObjectID) -> bool {
    let Ok(system) = AudioObjectID::try_from(kAudioObjectSystemObject) else {
        return false;
    };
    let mut address = AudioObjectPropertyAddress {
        mSelector: kAudioHardwarePropertyDefaultOutputDevice,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let size = u32::try_from(std::mem::size_of::<AudioObjectID>()).unwrap_or(4);
    let status = unsafe {
        AudioObjectSetPropertyData(
            system,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            size,
            NonNull::from(&device).cast::<c_void>(),
        )
    };
    status == 0
}

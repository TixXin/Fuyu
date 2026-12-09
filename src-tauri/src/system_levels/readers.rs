use std::sync::Arc;

use crate::win32::{
    audio::{
        AudioDevices, EndpointEpochs, EndpointNotificationSubscription, VolumeSubscription,
    },
    audio_outputs,
    brightness::DisplayBrightness,
    com::ComApartment,
    monitor_ddc,
};

use super::outputs::{classify_windows_output, sort_outputs, AudioOutputDevice};


pub(super) struct AudioThread {
    seen_epoch: u64,
    epochs: Option<Arc<EndpointEpochs>>,
    subscription: Option<EndpointNotificationSubscription>,
    devices: Option<AudioDevices>,
    _apartment: ComApartment,
}

pub(super) struct OutputVolume {
    inner: crate::win32::audio::OutputVolume,
    subscription: Option<VolumeSubscription>,
}

impl OutputVolume {
    pub(super) fn is_subscribed(&self) -> bool {
        self.subscription.is_some()
    }
}

pub(super) fn start_thread() -> Option<AudioThread> {
    let apartment = ComApartment::multithreaded().ok()?;
    let devices = AudioDevices::open().ok();
    let (subscription, epochs) = match devices.as_ref().and_then(|dev| dev.subscribe_endpoints().ok()) {
        Some((sub, ep)) => (Some(sub), Some(ep)),
        None => (None, None),
    };
    Some(AudioThread {
        seen_epoch: 0,
        epochs,
        subscription,
        devices,
        _apartment: apartment,
    })
}

pub(super) fn should_reopen_volume(
    thread: &mut AudioThread,
    has_volume: bool,
    fallback_due: bool,
) -> bool {
    if thread.subscription.is_some() {
        if let Some(epochs) = thread.epochs.as_ref() {
            let current = epochs.default_render_epoch();
            if current != thread.seen_epoch {
                thread.seen_epoch = current;
                return true;
            }
            return !has_volume && fallback_due;
        }
    }
    !has_volume || fallback_due
}

pub(super) fn volume_reading(volume: &OutputVolume) -> Option<(u32, bool)> {
    let level = volume.inner.level().ok()?.clamp(0.0, 1.0);
    Some(((level * 100.0).round() as u32, volume.inner.muted().ok()?))
}

pub(super) fn open_volume<F>(thread: &AudioThread, on_change: F) -> Option<OutputVolume>
where
    F: Fn(u32, bool) + Send + Sync + 'static,
{
    let inner = match thread.devices.as_ref() {
        Some(devices) => devices.default_render_output().ok()?.volume().ok()?,
        None => AudioDevices::open()
            .ok()?
            .default_render_output()
            .ok()?
            .volume()
            .ok()?,
    };
    let subscription = inner.subscribe(on_change).ok();
    Some(OutputVolume { inner, subscription })
}

pub(super) fn open_brightness() -> Option<DisplayBrightness> {
    DisplayBrightness::open().ok()
}

pub(super) fn brightness_percent(brightness: &DisplayBrightness) -> Option<u32> {
    brightness.percent()
}

fn default_volume() -> Option<crate::win32::audio::OutputVolume> {
    AudioDevices::open().ok()?.default_render_output().ok()?.volume().ok()
}

pub(super) fn read_now() -> (Option<(u32, bool)>, Option<u32>, bool) {
    let Ok(_apartment) = ComApartment::multithreaded() else {
        return (None, None, false);
    };
    let volume = default_volume().and_then(|volume| {
        let level = volume.level().ok()?.clamp(0.0, 1.0);
        Some(((level * 100.0).round() as u32, volume.muted().ok()?))
    });
    let panel = DisplayBrightness::open().ok();
    let (brightness, settable) = match panel.as_ref().and_then(|panel| Some((panel.percent()?, panel.can_set()))) {
        Some((percent, settable)) => (Some(percent), settable),
        None => {
            let level = monitor_ddc::percent();
            (level, level.is_some())
        }
    };
    (volume, brightness, settable)
}

pub(super) fn set_brightness_now(level: f32) -> bool {
    let Ok(_apartment) = ComApartment::multithreaded() else {
        return false;
    };
    let percent = (level * 100.0).round() as u8;
    if let Some(panel) = DisplayBrightness::open().ok().filter(|panel| panel.percent().is_some()) {
        return panel.set_percent(percent).is_ok();
    }
    monitor_ddc::set_percent(u32::from(percent))
}

pub(super) fn set_volume_now(level: f32) -> bool {
    let Ok(_apartment) = ComApartment::multithreaded() else {
        return false;
    };
    default_volume().is_some_and(|volume| volume.set_level(level).is_ok())
}

pub(super) fn set_muted_now(muted: bool) -> bool {
    let Ok(_apartment) = ComApartment::multithreaded() else {
        return false;
    };
    default_volume().is_some_and(|volume| volume.set_muted(muted).is_ok())
}

pub(super) fn read_volume_now() -> Option<(u32, bool)> {
    let _apartment = ComApartment::multithreaded().ok()?;
    default_volume().and_then(|volume| {
        let level = volume.level().ok()?.clamp(0.0, 1.0);
        Some(((level * 100.0).round() as u32, volume.muted().ok()?))
    })
}

pub(super) fn list_outputs_now() -> Vec<AudioOutputDevice> {
    let Ok(_apartment) = ComApartment::multithreaded() else {
        return Vec::new();
    };
    let Ok(devices) = AudioDevices::open() else {
        return Vec::new();
    };
    let default_id = audio_outputs::default_output_id(&devices);
    let Ok(active) = audio_outputs::active_outputs_from(&devices) else {
        return Vec::new();
    };
    let mut list: Vec<AudioOutputDevice> = active
        .into_iter()
        .filter(|info| !info.id.is_empty())
        .map(|info| {
            let is_default = default_id.as_deref() == Some(info.id.as_str());
            let name = if info.name.trim().is_empty() { info.id.clone() } else { info.name };
            let kind = classify_windows_output(info.form_factor, &info.enumerator, &name);
            AudioOutputDevice { id: info.id, name, kind, is_default }
        })
        .collect();
    sort_outputs(&mut list);
    list
}

pub(super) fn set_default_output_now(id: &str) -> bool {
    let Ok(_apartment) = ComApartment::multithreaded() else {
        return false;
    };
    audio_outputs::set_default_output(id).is_ok()
}

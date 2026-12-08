use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

use crate::macos::{
    audio::{self, DefaultOutputSubscription, VolumeSubscription},
    audio_devices,
    brightness::{self, BuiltinBrightness},
};

use super::outputs::{classify_macos_output, sort_outputs, AudioOutputDevice};

pub(super) struct AudioThread {
    seen_epoch: u64,
    epoch: Option<Arc<AtomicU64>>,
    _subscription: Option<DefaultOutputSubscription>,
}

pub(super) struct OutputVolume {
    device: u32,
    subscription: Option<VolumeSubscription>,
}

impl OutputVolume {
    pub(super) fn is_subscribed(&self) -> bool {
        self.subscription.is_some()
    }
}

pub(super) fn start_thread() -> Option<AudioThread> {
    let (subscription, epoch) = match audio::subscribe_default_output() {
        Some((sub, ep)) => (Some(sub), Some(ep)),
        None => (None, None),
    };
    Some(AudioThread { seen_epoch: 0, epoch, _subscription: subscription })
}

pub(super) fn should_reopen_volume(
    thread: &mut AudioThread,
    has_volume: bool,
    fallback_due: bool,
) -> bool {
    if let Some(epoch) = thread.epoch.as_ref() {
        let current = epoch.load(Ordering::SeqCst);
        if current != thread.seen_epoch {
            thread.seen_epoch = current;
            return true;
        }
        return !has_volume && fallback_due;
    }
    !has_volume || fallback_due
}

pub(super) fn volume_reading(device: &OutputVolume) -> Option<(u32, bool)> {
    let level = audio::volume(device.device)?.clamp(0.0, 1.0);
    Some(((level * 100.0).round() as u32, audio::muted(device.device)))
}

pub(super) fn open_volume<F>(_thread: &AudioThread, on_change: F) -> Option<OutputVolume>
where
    F: Fn(u32, bool) + Send + Sync + 'static,
{
    let device = audio::default_output()?;
    let subscription = audio::subscribe_volume(device, on_change);
    Some(OutputVolume { device, subscription })
}

pub(super) fn open_brightness() -> Option<BuiltinBrightness> {
    brightness::open()
}

pub(super) fn brightness_percent(brightness: &BuiltinBrightness) -> Option<u32> {
    brightness.level().map(|level| (level * 100.0).round() as u32)
}

pub(super) fn read_now() -> (Option<(u32, bool)>, Option<u32>, bool) {
    let volume = audio::default_output()
        .map(|device| OutputVolume { device, subscription: None })
        .as_ref()
        .and_then(volume_reading);
    let brightness = open_brightness();
    let percent = brightness.as_ref().and_then(brightness_percent);
    (volume, percent, percent.is_some() && brightness.as_ref().is_some_and(BuiltinBrightness::can_set))
}

pub(super) fn set_brightness_now(level: f32) -> bool {
    open_brightness().is_some_and(|brightness| brightness.set_level(level))
}

pub(super) fn set_volume_now(level: f32) -> bool {
    audio::default_output().is_some_and(|device| audio::set_volume(device, level))
}

pub(super) fn set_muted_now(muted: bool) -> bool {
    audio::default_output().is_some_and(|device| audio::set_muted(device, muted))
}

pub(super) fn read_volume_now() -> Option<(u32, bool)> {
    audio::default_output().map(|device| OutputVolume { device, subscription: None }).as_ref().and_then(volume_reading)
}

pub(super) fn list_outputs_now() -> Vec<AudioOutputDevice> {
    let default_id = audio::default_output();
    let mut list: Vec<AudioOutputDevice> = audio_devices::output_details()
        .into_iter()
        .map(|detail| {
            let is_default = default_id == Some(detail.id);
            let kind = classify_macos_output(detail.transport_code, detail.has_input, &detail.name);
            AudioOutputDevice { id: detail.uid, name: detail.name, kind, is_default }
        })
        .collect();
    sort_outputs(&mut list);
    list
}

pub(super) fn set_default_output_now(id: &str) -> bool {
    audio_devices::set_default_output_by_uid(id)
}

#[cfg(test)]
mod tests {
    use std::sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    };

    use super::{open_volume, should_reopen_volume, start_thread, volume_reading, AudioThread};

    #[test]
    fn the_default_output_has_a_volume_when_there_is_one() {
        let thread = start_thread().expect("audio thread starts");
        if let Some(device) = open_volume(&thread, |_, _| {}) {
            if let Some((percent, _)) = volume_reading(&device) {
                assert!(device.is_subscribed());
                assert!(percent <= 100);
            }
        }
    }

    #[test]
    fn subscribed_default_output_only_reopens_on_epoch_change_or_missing_device() {
        let epoch = Arc::new(AtomicU64::new(0));
        let mut thread = AudioThread { seen_epoch: 0, epoch: Some(Arc::clone(&epoch)), _subscription: None };
        assert!(!should_reopen_volume(&mut thread, true, true));
        assert!(should_reopen_volume(&mut thread, false, true));
        assert!(!should_reopen_volume(&mut thread, false, false));
        epoch.fetch_add(1, Ordering::SeqCst);
        assert!(should_reopen_volume(&mut thread, true, false));
        assert!(!should_reopen_volume(&mut thread, true, true));
    }
}

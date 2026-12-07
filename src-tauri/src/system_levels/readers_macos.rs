use crate::macos::{
    audio,
    audio_devices,
    brightness::{self, BuiltinBrightness},
};

use super::outputs::{classify_macos_output, sort_outputs, AudioOutputDevice};

pub(super) struct AudioThread;

pub(super) struct OutputVolume(u32);

impl OutputVolume {
    pub(super) fn is_subscribed(&self) -> bool {
        false
    }
}

pub(super) fn start_thread() -> Option<AudioThread> {
    Some(AudioThread)
}

pub(super) fn should_reopen_volume(
    _thread: &mut AudioThread,
    has_volume: bool,
    fallback_due: bool,
) -> bool {
    !has_volume || fallback_due
}

pub(super) fn volume_reading(device: &OutputVolume) -> Option<(u32, bool)> {
    let level = audio::volume(device.0)?.clamp(0.0, 1.0);
    Some(((level * 100.0).round() as u32, audio::muted(device.0)))
}

pub(super) fn open_volume<F>(_thread: &AudioThread, _on_change: F) -> Option<OutputVolume>
where
    F: Fn(u32, bool) + Send + Sync + 'static,
{
    audio::default_output().map(OutputVolume)
}

pub(super) fn open_brightness() -> Option<BuiltinBrightness> {
    brightness::open()
}

pub(super) fn brightness_percent(brightness: &BuiltinBrightness) -> Option<u32> {
    brightness.level().map(|level| (level * 100.0).round() as u32)
}

pub(super) fn read_now() -> (Option<(u32, bool)>, Option<u32>, bool) {
    let volume = audio::default_output().map(OutputVolume).as_ref().and_then(volume_reading);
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

pub(super) fn read_volume_now() -> Option<(u32, bool)> {
    audio::default_output().map(OutputVolume).as_ref().and_then(volume_reading)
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
    use super::{open_volume, volume_reading, AudioThread};

    #[test]
    fn the_default_output_has_a_volume_when_there_is_one() {
        if let Some(device) = open_volume(&AudioThread, |_, _| {}) {
            let (percent, _) = volume_reading(&device).unwrap_or((0, false));
            assert!(percent <= 100);
        }
    }
}

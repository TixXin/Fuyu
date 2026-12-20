#[cfg(any(windows, test))]
pub mod native_osd_state;
pub mod commands;
pub mod outputs;
#[cfg_attr(target_os = "macos", path = "readers_macos.rs")]
pub mod readers;

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use serde::Serialize;

use outputs::AudioOutputDevice;
use readers::{
    brightness_percent, list_outputs_now, open_brightness, open_volume, read_now, should_reopen_volume, start_thread, volume_reading, OutputVolume,
};

pub const LEVEL_CHANGED_EVENT: &str = "system-level-changed";
pub const AUDIO_OUTPUTS_CHANGED_EVENT: &str = "audio-outputs-changed";

const VOLUME_POLL: Duration = Duration::from_millis(100);
const BRIGHTNESS_POLL: Duration = Duration::from_millis(400);
const BRIGHTNESS_RESTING_POLL: Duration = Duration::from_secs(1);
const BRIGHTNESS_RESTING_AFTER: Duration = Duration::from_secs(20);
const ENDPOINT_CHECK: Duration = Duration::from_secs(1);
const DEVICE_REFRESH: Duration = Duration::from_secs(5);
const BRIGHTNESS_RETRY: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum LevelChange {
    Volume { level: f32, muted: bool },
    Brightness { level: f32 },
}

#[derive(Debug, Default)]
pub struct LevelTracker<T> {
    last: Option<T>,
}

impl<T: PartialEq + Copy> LevelTracker<T> {
    pub fn changed(&mut self, reading: T) -> bool {
        let changed = self.last.is_some_and(|last| last != reading);
        self.last = Some(reading);
        changed
    }

    pub fn reset(&mut self) {
        self.last = None;
    }
}

pub trait LevelSink: Send + Sync + 'static {
    fn level_changed(&self, change: LevelChange);
    fn outputs_changed(&self, outputs: &[AudioOutputDevice]);
    fn stopped(&self);
}

fn brightness_wait(has_brightness: bool, unchanged_for: Duration) -> Duration {
    if !has_brightness {
        BRIGHTNESS_RETRY
    } else if unchanged_for >= BRIGHTNESS_RESTING_AFTER {
        BRIGHTNESS_RESTING_POLL
    } else {
        BRIGHTNESS_POLL
    }
}

pub fn watch(sink: &Arc<dyn LevelSink>, wait_for: impl Fn(Duration) -> bool) {
    let Some(mut thread) = start_thread() else {
        return;
    };
    let emit = |change: LevelChange| sink.level_changed(change);
    let volume_tracker = Arc::new(Mutex::new(LevelTracker::default()));
    let mut brightness_tracker = LevelTracker::default();
    let mut volume: Option<OutputVolume> = None;
    let mut volume_opened = Instant::now() - DEVICE_REFRESH;
    let mut last_outputs: Option<Vec<AudioOutputDevice>> = None;
    let brightness = open_brightness();
    let mut brightness_read = Instant::now() - BRIGHTNESS_POLL;
    let mut has_brightness = true;
    let mut brightness_changed_at = Instant::now();
    loop {
        if should_reopen_volume(
            &mut thread,
            volume.is_some(),
            volume_opened.elapsed() >= DEVICE_REFRESH,
        ) {
            let had_volume = volume.is_some();
            let tracker = Arc::clone(&volume_tracker);
            let handle = Arc::clone(sink);
            let next_volume = open_volume(&thread, move |percent, muted| {
                let changed = tracker
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .changed((percent, muted));
                if changed {
                    handle.level_changed(LevelChange::Volume { level: percent as f32 / 100.0, muted });
                }
            });
            let initial = next_volume.as_ref().and_then(volume_reading);
            let reopened_change = {
                let mut guard = volume_tracker.lock().unwrap_or_else(PoisonError::into_inner);
                if !had_volume {
                    guard.reset();
                }
                initial.filter(|&reading| guard.changed(reading))
            };
            if let Some((percent, muted)) = reopened_change {
                emit(LevelChange::Volume { level: percent as f32 / 100.0, muted });
            }
            let outputs = list_outputs_now();
            if had_volume && last_outputs.as_ref() != Some(&outputs) {
                sink.outputs_changed(&outputs);
            }
            last_outputs = Some(outputs);
            volume = next_volume;
            volume_opened = Instant::now();
        }
        let subscribed = volume.as_ref().is_some_and(OutputVolume::is_subscribed);
        if !subscribed {
            if let Some((percent, muted)) = volume.as_ref().and_then(volume_reading) {
                let changed = volume_tracker
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .changed((percent, muted));
                if changed {
                    emit(LevelChange::Volume { level: percent as f32 / 100.0, muted });
                }
            }
        }
        let wait = brightness_wait(has_brightness, brightness_changed_at.elapsed());
        if brightness_read.elapsed() >= wait {
            brightness_read = Instant::now();
            let percent = brightness.as_ref().and_then(brightness_percent);
            has_brightness = percent.is_some();
            if let Some(percent) = percent.filter(|&percent| brightness_tracker.changed(percent)) {
                brightness_changed_at = Instant::now();
                emit(LevelChange::Brightness { level: percent as f32 / 100.0 });
            }
        }
        let sleep_for = if subscribed {
            wait.min(ENDPOINT_CHECK)
        } else {
            VOLUME_POLL
        };
        if wait_for(sleep_for) {
            sink.stopped();
            return;
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SystemLevels {
    pub volume: Option<f32>,
    pub muted: bool,
    pub brightness: Option<f32>,
    pub brightness_settable: bool,
}

pub fn read_levels_snapshot() -> SystemLevels {
    let (volume, brightness, brightness_settable) = read_now();
    SystemLevels {
        volume: volume.map(|(percent, _)| percent as f32 / 100.0),
        muted: volume.is_some_and(|(_, muted)| muted),
        brightness: brightness.map(|percent| percent as f32 / 100.0),
        brightness_settable,
    }
}

pub fn should_hide_native_osd_for(is_windows: bool, island_open: bool, plugin_enabled: bool, hide_native_osd: bool, quiet: bool) -> bool {
    is_windows && island_open && plugin_enabled && hide_native_osd && !quiet
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_reading_is_a_starting_point_and_later_ones_are_changes() {
        let mut tracker = LevelTracker::default();
        assert!(!tracker.changed((40, false)));
        assert!(!tracker.changed((40, false)));
        assert!(tracker.changed((42, false)));
        assert!(tracker.changed((42, true)));
        tracker.reset();
        assert!(!tracker.changed((10, false)));
    }

    #[test]
    fn brightness_polling_slows_down_while_nothing_changes() {
        assert_eq!(brightness_wait(true, Duration::from_secs(1)), BRIGHTNESS_POLL);
        assert_eq!(brightness_wait(true, BRIGHTNESS_RESTING_AFTER), BRIGHTNESS_RESTING_POLL);
        assert_eq!(brightness_wait(false, Duration::ZERO), BRIGHTNESS_RETRY);
    }

    #[test]
    fn changes_reach_the_island_as_tagged_json() {
        let volume = serde_json::to_value(LevelChange::Volume { level: 0.5, muted: true }).unwrap();
        assert_eq!(volume, serde_json::json!({ "kind": "volume", "level": 0.5, "muted": true }));
        let brightness = serde_json::to_value(LevelChange::Brightness { level: 0.25 }).unwrap();
        assert_eq!(brightness, serde_json::json!({ "kind": "brightness", "level": 0.25 }));
    }

    #[test]
    fn native_osd_is_restored_when_the_island_closes_or_goes_quiet() {
        assert!(should_hide_native_osd_for(true, true, true, true, false));
        assert!(!should_hide_native_osd_for(true, false, true, true, false));
        assert!(!should_hide_native_osd_for(true, true, false, true, false));
        assert!(!should_hide_native_osd_for(true, true, true, false, false));
        assert!(!should_hide_native_osd_for(true, true, true, true, true));
        assert!(!should_hide_native_osd_for(false, true, true, true, false));
    }
}

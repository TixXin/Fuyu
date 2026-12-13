#[cfg_attr(not(windows), path = "native_osd_unsupported.rs")]
mod native_osd;
#[cfg(any(windows, test))]
mod native_osd_state;
pub(crate) mod outputs;
#[cfg_attr(target_os = "macos", path = "readers_macos.rs")]
mod readers;

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::AppHandle;

use crate::plugin_kernel::{
    builtins::{self, Background},
    worker::{Stop, Worker},
};
use crate::user_error::UserError;
use outputs::AudioOutputDevice;
use readers::{
    brightness_percent, list_outputs_now, open_brightness, open_volume, read_now, read_volume_now,
    set_brightness_now, set_default_output_now, set_muted_now, set_volume_now, should_reopen_volume,
    start_thread, volume_reading, OutputVolume,
};

pub(crate) const LEVEL_CHANGED_EVENT: &str = "system-level-changed";
pub(crate) const AUDIO_OUTPUTS_CHANGED_EVENT: &str = "audio-outputs-changed";
const PLUGIN_ID: &str = "system-levels";
const WATCHER: &str = "watcher";

const VOLUME_POLL: Duration = Duration::from_millis(100);
const BRIGHTNESS_POLL: Duration = Duration::from_millis(400);
const ENDPOINT_CHECK: Duration = Duration::from_secs(1);
const DEVICE_REFRESH: Duration = Duration::from_secs(5);
const BRIGHTNESS_RETRY: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub(crate) enum LevelChange {
    Volume { level: f32, muted: bool },
    Brightness { level: f32 },
}

#[derive(Debug, Default)]
pub(crate) struct LevelTracker<T> {
    last: Option<T>,
}

impl<T: PartialEq + Copy> LevelTracker<T> {
    pub(crate) fn changed(&mut self, reading: T) -> bool {
        let changed = self.last.is_some_and(|last| last != reading);
        self.last = Some(reading);
        changed
    }

    pub(crate) fn reset(&mut self) {
        self.last = None;
    }
}

fn watch(app: &AppHandle, stop: &Stop) {
    let Some(mut thread) = start_thread() else {
        return;
    };
    let emit = |change: LevelChange| {
        sync_native_osd();
        native_osd::notify_level_change();
        let _ = crate::island::entry::tell(app, LEVEL_CHANGED_EVENT, change);
        crate::plugin_kernel::system_control::notify_change("levels");
    };
    let volume_tracker = Arc::new(Mutex::new(LevelTracker::default()));
    let mut brightness_tracker = LevelTracker::default();
    let mut volume: Option<OutputVolume> = None;
    let mut volume_opened = Instant::now() - DEVICE_REFRESH;
    let mut last_outputs: Option<Vec<AudioOutputDevice>> = None;
    let brightness = open_brightness();
    let mut brightness_read = Instant::now() - BRIGHTNESS_POLL;
    let mut has_brightness = true;
    loop {
        if should_reopen_volume(
            &mut thread,
            volume.is_some(),
            volume_opened.elapsed() >= DEVICE_REFRESH,
        ) {
            let had_volume = volume.is_some();
            let tracker = Arc::clone(&volume_tracker);
            let handle = app.clone();
            let next_volume = open_volume(&thread, move |percent, muted| {
                let changed = tracker
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .changed((percent, muted));
                if changed {
                    sync_native_osd();
                    native_osd::notify_level_change();
                    let _ = crate::island::entry::tell(
                        &handle,
                        LEVEL_CHANGED_EVENT,
                        LevelChange::Volume { level: percent as f32 / 100.0, muted },
                    );
                    crate::plugin_kernel::system_control::notify_change("levels");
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
                let _ = crate::island::entry::tell(app, AUDIO_OUTPUTS_CHANGED_EVENT, &outputs);
                crate::plugin_kernel::system_control::notify_change("audioOutputs");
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
        let wait = if has_brightness { BRIGHTNESS_POLL } else { BRIGHTNESS_RETRY };
        if brightness_read.elapsed() >= wait {
            brightness_read = Instant::now();
            let percent = brightness.as_ref().and_then(brightness_percent);
            has_brightness = percent.is_some();
            if let Some(percent) = percent.filter(|&percent| brightness_tracker.changed(percent)) {
                emit(LevelChange::Brightness { level: percent as f32 / 100.0 });
            }
        }
        let sleep_for = if subscribed {
            wait.min(ENDPOINT_CHECK)
        } else {
            VOLUME_POLL
        };
        if stop.wait(sleep_for) {
            native_osd::set_enabled(false);
            return;
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SystemLevels {
    pub(crate) volume: Option<f32>,
    pub(crate) muted: bool,
    pub(crate) brightness: Option<f32>,
    pub(crate) brightness_settable: bool,
}

static BRIGHTNESS_WRITES: Mutex<()> = Mutex::new(());

pub(crate) fn read_levels_snapshot() -> SystemLevels {
    let (volume, brightness, brightness_settable) = read_now();
    SystemLevels {
        volume: volume.map(|(percent, _)| percent as f32 / 100.0),
        muted: volume.is_some_and(|(_, muted)| muted),
        brightness: brightness.map(|percent| percent as f32 / 100.0),
        brightness_settable,
    }
}

pub(crate) fn set_brightness_value(level: f32) -> bool {
    let _writing = BRIGHTNESS_WRITES.lock().unwrap_or_else(PoisonError::into_inner);
    if level.is_finite() && set_brightness_now(level.clamp(0.0, 1.0)) {
        crate::plugin_kernel::system_control::notify_change("levels");
        true
    } else {
        false
    }
}

pub(crate) fn set_volume_value(level: f32) -> bool {
    if level.is_finite() && set_volume_now(level.clamp(0.0, 1.0)) {
        crate::plugin_kernel::system_control::notify_change("levels");
        true
    } else {
        false
    }
}

pub(crate) fn set_muted_value(muted: bool) -> bool {
    if set_muted_now(muted) {
        crate::plugin_kernel::system_control::notify_change("levels");
        true
    } else {
        false
    }
}

pub(crate) fn list_audio_outputs() -> Vec<AudioOutputDevice> {
    list_outputs_now()
}

pub(crate) fn set_default_audio_output_by_id(app: Option<&AppHandle>, id: &str) -> Option<Vec<AudioOutputDevice>> {
    let trimmed = id.trim();
    if trimmed.is_empty() || !set_default_output_now(trimmed) {
        return None;
    }
    let outputs = list_outputs_now();
    if let Some(app) = app {
        let _ = crate::island::entry::tell(app, AUDIO_OUTPUTS_CHANGED_EVENT, &outputs);
        if let Some((percent, muted)) = read_volume_now() {
            let _ = crate::island::entry::tell(
                app,
                LEVEL_CHANGED_EVENT,
                LevelChange::Volume { level: percent as f32 / 100.0, muted },
            );
        }
    }
    crate::plugin_kernel::system_control::notify_change("audioOutputs");
    crate::plugin_kernel::system_control::notify_change("levels");
    Some(outputs)
}

#[tauri::command]
pub async fn get_system_levels() -> SystemLevels {
    read_levels_snapshot()
}

#[tauri::command]
pub async fn set_system_brightness(level: f32) -> Result<(), UserError> {
    if set_brightness_value(level) {
        Ok(())
    } else {
        Err(UserError::new("systemLevels.brightness", "Could not change the screen brightness."))
    }
}

#[tauri::command]
pub async fn set_system_volume(level: f32) -> Result<(), UserError> {
    if set_volume_value(level) {
        Ok(())
    } else {
        Err(UserError::new("systemLevels.volume", "Could not change the system volume."))
    }
}

#[tauri::command]
pub async fn get_audio_outputs() -> Vec<AudioOutputDevice> {
    list_audio_outputs()
}

#[tauri::command]
pub async fn set_default_audio_output(
    app: AppHandle,
    id: String,
) -> Result<Vec<AudioOutputDevice>, UserError> {
    set_default_audio_output_by_id(Some(&app), &id).ok_or_else(|| {
        UserError::new(
            "systemLevels.audioOutput",
            "Could not switch the audio output device.",
        )
    })
}

pub(crate) fn should_hide_native_osd_for(
    is_windows: bool,
    island_open: bool,
    plugin_enabled: bool,
    hide_native_osd: bool,
    quiet: bool,
) -> bool {
    is_windows && island_open && plugin_enabled && hide_native_osd && !quiet
}

pub(crate) fn sync_native_osd() {
    let config_enabled = builtins::config(PLUGIN_ID)
        .get("hideNativeOsd")
        .and_then(serde_json::Value::as_bool)
        == Some(true);
    let hide = should_hide_native_osd_for(
        cfg!(windows),
        crate::kernel::shell::island_open(),
        builtins::is_enabled(PLUGIN_ID),
        config_enabled,
        crate::kernel::shell::game_quiet(),
    );
    native_osd::set_enabled(hide);
}

struct SystemLevelsWatcher(Worker);

impl Background for SystemLevelsWatcher {
    fn start(&self) -> Result<(), String> {
        let result = self.0.start();
        sync_native_osd();
        result
    }

    fn stop(&self) {
        self.0.stop();
        native_osd::set_enabled(false);
    }

    fn running(&self) -> bool {
        self.0.running()
    }

    fn configure(&self, _config: &serde_json::Map<String, serde_json::Value>) {
        sync_native_osd();
    }
}

#[tauri::command]
pub async fn set_hide_native_osd(enabled: bool) {
    native_osd::set_enabled(enabled && crate::kernel::shell::island_open());
}

pub(crate) fn init(app: &AppHandle) {
    native_osd::init(app);
    let app = app.clone();
    let watcher = SystemLevelsWatcher(Worker::new("system-levels", move |stop| watch(&app, &stop)));
    if let Err(error) = builtins::register(PLUGIN_ID, WATCHER, Arc::new(watcher)) {
        eprintln!("[plugins-v3] {error}");
    }
    sync_native_osd();
}

pub(crate) fn shutdown() {
    native_osd::shutdown();
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::system_levels::get_system_levels,
            crate::system_levels::set_system_volume,
            crate::system_levels::set_system_brightness,
            crate::system_levels::set_hide_native_osd,
            crate::system_levels::get_audio_outputs,
            crate::system_levels::set_default_audio_output,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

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
    fn changes_reach_the_island_as_tagged_json() {
        let volume = serde_json::to_value(LevelChange::Volume { level: 0.5, muted: true }).unwrap();
        assert_eq!(volume, serde_json::json!({ "kind": "volume", "level": 0.5, "muted": true }));
        let brightness = serde_json::to_value(LevelChange::Brightness { level: 0.25 }).unwrap();
        assert_eq!(brightness, serde_json::json!({ "kind": "brightness", "level": 0.25 }));
    }

    #[test]
    fn the_watcher_is_the_background_listed_for_system_levels() {
        let catalog = crate::plugin_kernel::builtins::catalog();
        let plugin = catalog.iter().find(|plugin| plugin.id == PLUGIN_ID).expect("system-levels is a built-in plugin");
        assert_eq!(plugin.background.as_deref(), Some(&[WATCHER.to_owned()][..]));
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

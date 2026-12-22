#[cfg_attr(not(windows), path = "native_osd_unsupported.rs")]
mod native_osd;

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use fuyu_kernel::system_levels::{
    readers::{list_outputs_now, read_volume_now, set_brightness_now, set_default_output_now, set_muted_now, set_volume_now},
    should_hide_native_osd_for, watch as watch_levels, LevelChange, LevelSink, AUDIO_OUTPUTS_CHANGED_EVENT, LEVEL_CHANGED_EVENT,
};
pub(crate) use fuyu_kernel::system_levels::{outputs, read_levels_snapshot, SystemLevels};
use tauri::AppHandle;

use crate::plugin_kernel::{
    builtins::{self, Background},
    worker::Worker,
};
use crate::user_error::UserError;
use outputs::AudioOutputDevice;

const PLUGIN_ID: &str = "system-levels";
const WATCHER: &str = "watcher";

struct AppLevels(AppHandle);

impl LevelSink for AppLevels {
    fn level_changed(&self, change: LevelChange) {
        sync_native_osd();
        native_osd::notify_level_change();
        let _ = crate::island::entry::tell(&self.0, LEVEL_CHANGED_EVENT, change);
        crate::plugin_kernel::system_control::notify_change("levels");
    }

    fn outputs_changed(&self, outputs: &[AudioOutputDevice]) {
        let _ = crate::island::entry::tell(&self.0, AUDIO_OUTPUTS_CHANGED_EVENT, outputs);
        crate::plugin_kernel::system_control::notify_change("audioOutputs");
    }

    fn stopped(&self) {
        native_osd::set_enabled(false);
    }
}

fn percent_of(level: f32) -> u32 {
    (level.clamp(0.0, 1.0) * 100.0).round() as u32
}

static BRIGHTNESS_WRITES: Mutex<()> = Mutex::new(());

pub(crate) fn set_brightness_value(level: f32) -> bool {
    let _writing = BRIGHTNESS_WRITES.lock().unwrap_or_else(PoisonError::into_inner);
    if level.is_finite() && set_brightness_now(level.clamp(0.0, 1.0)) {
        crate::plugin_kernel::system_control::notify_change("levels");
        true
    } else {
        false
    }
}

fn change_volume(level: f32, from: Option<f32>, before: Option<(u32, bool)>, set: impl FnOnce(f32) -> bool, unmute: impl FnOnce() -> bool) -> bool {
    let level = level.clamp(0.0, 1.0);
    if !level.is_finite() || !set(level) {
        return false;
    }
    let percent = percent_of(level);
    let from = from.filter(|level| level.is_finite()).map(percent_of);
    let louder = |earlier: u32| percent > from.unwrap_or(earlier) || percent == 100;
    if before.is_some_and(|(earlier, muted)| muted && louder(earlier)) && !unmute() {
        eprintln!("the volume went up but the sound could not be unmuted");
    }
    true
}

pub(crate) fn set_volume_value(level: f32, from: Option<f32>) -> bool {
    if change_volume(level, from, read_volume_now(), set_volume_now, || set_muted_now(false)) {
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
pub async fn get_system_levels() -> serde_json::Value {
    crate::kernel::system_table::call("get_system_levels")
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
pub async fn set_system_volume(level: f32, from: Option<f32>) -> Result<(), UserError> {
    if set_volume_value(level, from) {
        Ok(())
    } else {
        Err(UserError::new("systemLevels.volume", "Could not change the system volume."))
    }
}

#[tauri::command]
pub async fn get_audio_outputs() -> serde_json::Value {
    crate::kernel::system_table::call("get_audio_outputs")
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
    let watcher = SystemLevelsWatcher(Worker::new("system-levels", move |stop| {
        let sink: Arc<dyn LevelSink> = Arc::new(AppLevels(app.clone()));
        watch_levels(&sink, |interval: Duration| stop.wait(interval));
    }));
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
    use super::{change_volume, PLUGIN_ID, WATCHER};
    use std::cell::Cell;

    #[test]
    fn turning_the_volume_up_unmutes_only_when_it_was_muted() {
        let step = |level: f32, works: bool, from: Option<f32>, before: Option<(u32, bool)>| {
            let unmuted = Cell::new(false);
            let changed = change_volume(level, from, before, |_| works, || {
                unmuted.set(true);
                true
            });
            (changed, unmuted.get())
        };
        let turn = |level: f32, works: bool, before: Option<(u32, bool)>| step(level, works, None, before);
        let muted_at = |percent: u32| Some((percent, true));
        assert_eq!(turn(0.55, true, muted_at(50)), (true, true));
        assert_eq!(turn(0.55, true, Some((50, false))), (true, false));
        assert_eq!(turn(0.55, false, muted_at(50)), (false, false));
        assert_eq!(turn(0.45, true, muted_at(50)), (true, false), "turned down");
        assert_eq!(turn(0.5, true, muted_at(50)), (true, false), "unchanged");
        assert_eq!(turn(0.07, true, muted_at(7)), (true, false), "unchanged after rounding");
        assert_eq!(turn(0.0, true, muted_at(50)), (true, false));
        assert_eq!(turn(1.4, true, muted_at(100)), (true, true), "turned up at the top");
        assert_eq!(turn(1.0, true, Some((100, false))), (true, false));
        assert_eq!(turn(0.95, true, muted_at(100)), (true, false), "turned down from the top");
        assert_eq!(step(0.3, true, Some(0.5), muted_at(25)), (true, false), "a drag that went down and a little back up");
        assert_eq!(step(0.55, true, Some(0.5), muted_at(25)), (true, true), "a drag that ended louder than it began");
        assert_eq!(step(0.55, true, Some(f32::NAN), muted_at(50)), (true, true));
        assert_eq!(turn(0.55, true, None), (true, false), "the level before is unknown");
        assert_eq!(turn(f32::NAN, true, muted_at(50)), (false, false));
    }

    #[test]
    fn the_watcher_is_the_background_listed_for_system_levels() {
        let catalog = crate::plugin_kernel::builtins::catalog();
        let plugin = catalog.iter().find(|plugin| plugin.id == PLUGIN_ID).expect("system-levels is a built-in plugin");
        assert_eq!(plugin.background.as_deref(), Some(&[WATCHER.to_owned()][..]));
    }
}

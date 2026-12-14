#[cfg(target_os = "macos")]
mod adapter_macos;
#[cfg(target_os = "macos")]
mod applescript_macos;
#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod audio_fallback;
mod background;
mod cache;
#[cfg_attr(target_os = "macos", path = "events_macos.rs")]
mod events;
mod host;
#[cfg(windows)]
mod reconnect;
#[cfg_attr(target_os = "macos", path = "service_macos.rs")]
mod service;
#[cfg(windows)]
mod session;
mod state;
mod timeline_clock;

use tauri::Manager;

pub(crate) use fuyu_kernel::media_control::{is_enabled, players, source_app, PLUGIN_ID};
pub use players::CustomMediaPlayer;

#[cfg(debug_assertions)]
pub(crate) mod dev_override {
    use fuyu_kernel::events::{EventSink, Target};
    use serde_json::Value;

    pub(crate) use fuyu_kernel::media_control::dev_override::{
        get_audio_level, get_state, run_command, seek, set, set_volume, DevMediaInput,
        LAB_SOURCE_APP,
    };

    struct AppSink;

    impl EventSink for AppSink {
        fn send(&self, target: Target, name: &str, payload: Value) {
            crate::kernel::send(target, name, payload);
        }
    }

    pub(crate) fn emit_change(_app: &tauri::AppHandle, kind: &'static str) {
        fuyu_kernel::media_control::dev_override::emit_change(&AppSink, kind);
    }
}

pub(crate) fn init(app: &tauri::AppHandle) {
    if let Ok(home) = crate::home_dir::fuyu_home(app.path()) {
        players::init_custom_players(&home);
    }
    background::register(app);
}

pub(crate) fn pause_if_playing() {
    if !is_enabled() {
        return;
    }
    if let Ok(state) = service::get_state(None) {
        if state.available && state.playback_status == "playing" {
            let _ = service::run_command(service::MediaCommand::PlayPause, None);
        }
    }
}

fn switched_on() -> Result<(), String> {
    if is_enabled() {
        Ok(())
    } else {
        Err("Music is switched off in Fuyu.".to_string())
    }
}

#[tauri::command]
pub async fn get_media_state(target: Option<String>) -> Result<service::MediaState, String> {
    if !is_enabled() {
        return Ok(service::MediaState::empty());
    }
    #[cfg(debug_assertions)]
    if let Some(state) = dev_override::get_state() {
        return Ok(state);
    }
    tauri::async_runtime::spawn_blocking(move || service::get_state(target))
        .await
        .map_err(|error| format!("Failed to join the media state task: {error}"))?
}

#[tauri::command]
pub async fn get_audio_level() -> Result<service::AudioLevel, String> {
    if !is_enabled() {
        return Ok(service::AudioLevel::silent());
    }
    #[cfg(debug_assertions)]
    if let Some(level) = dev_override::get_audio_level() {
        return Ok(level);
    }
    tauri::async_runtime::spawn_blocking(service::get_audio_level)
        .await
        .map_err(|error| format!("Failed to join the audio level task: {error}"))?
}

#[tauri::command]
pub async fn media_play_pause(target: Option<String>) -> Result<service::MediaState, String> {
    run_media_command(service::MediaCommand::PlayPause, target).await
}

#[tauri::command]
pub async fn media_next(target: Option<String>) -> Result<service::MediaState, String> {
    run_media_command(service::MediaCommand::Next, target).await
}

#[tauri::command]
pub async fn media_previous(target: Option<String>) -> Result<service::MediaState, String> {
    run_media_command(service::MediaCommand::Previous, target).await
}

#[tauri::command]
pub async fn media_toggle_shuffle(target: Option<String>) -> Result<service::MediaState, String> {
    run_media_command(service::MediaCommand::ToggleShuffle, target).await
}

#[tauri::command]
pub async fn media_cycle_repeat(target: Option<String>) -> Result<service::MediaState, String> {
    run_media_command(service::MediaCommand::CycleRepeat, target).await
}

#[tauri::command]
pub async fn media_seek(
    position_ms: i64,
    target: Option<String>,
) -> Result<service::MediaState, String> {
    switched_on()?;
    #[cfg(debug_assertions)]
    if let Some(state) = dev_override::seek(position_ms) {
        return Ok(state);
    }
    tauri::async_runtime::spawn_blocking(move || service::seek(position_ms, target))
        .await
        .map_err(|error| format!("Failed to join the media seek task: {error}"))?
}

#[tauri::command]
pub async fn media_set_volume(level: f32) -> Result<service::MediaState, String> {
    switched_on()?;
    #[cfg(debug_assertions)]
    if let Some(state) = dev_override::set_volume(level) {
        return Ok(state);
    }
    tauri::async_runtime::spawn_blocking(move || service::set_volume(level))
        .await
        .map_err(|error| format!("Failed to join the media volume task: {error}"))?
}

#[tauri::command]
pub async fn get_custom_media_players(
    app: tauri::AppHandle,
) -> Result<Vec<CustomMediaPlayer>, String> {
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || players::get_custom_players(&home))
        .await
        .map_err(|error| format!("Failed to join the custom media players task: {error}"))?
}

#[tauri::command]
pub async fn add_custom_media_player(
    app: tauri::AppHandle,
    id: String,
    label: Option<String>,
) -> Result<Vec<CustomMediaPlayer>, String> {
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        players::add_custom_player(&home, &id, label.as_deref())
    })
    .await
    .map_err(|error| format!("Failed to join the add custom media player task: {error}"))?
}

#[tauri::command]
pub async fn remove_custom_media_player(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<CustomMediaPlayer>, String> {
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || players::remove_custom_player(&home, &id))
        .await
        .map_err(|error| format!("Failed to join the remove custom media player task: {error}"))?
}

#[tauri::command]
pub async fn list_media_player_candidates() -> Result<Vec<CustomMediaPlayer>, String> {
    tauri::async_runtime::spawn_blocking(service::list_candidates)
        .await
        .map_err(|error| format!("Failed to join the media player candidates task: {error}"))
}

async fn run_media_command(
    command: service::MediaCommand,
    target: Option<String>,
) -> Result<service::MediaState, String> {
    switched_on()?;
    #[cfg(debug_assertions)]
    if let Some(state) = dev_override::run_command(command) {
        return Ok(state);
    }
    tauri::async_runtime::spawn_blocking(move || service::run_command(command, target))
        .await
        .map_err(|error| format!("Failed to join the media command task: {error}"))?
}

#[tauri::command]
pub async fn get_media_source_app(source: String) -> Result<source_app::MediaSourceApp, String> {
    if !is_enabled() {
        return Ok(source_app::MediaSourceApp::default());
    }
    tauri::async_runtime::spawn_blocking(move || source_app::describe(&source))
        .await
        .map_err(|error| format!("Failed to join the media source app task: {error}"))
}

#[tauri::command]
pub async fn is_media_source_frontmost(source: String) -> Result<bool, String> {
    if !is_enabled() {
        return Ok(false);
    }
    tauri::async_runtime::spawn_blocking(move || source_app::is_frontmost(source.trim()))
        .await
        .map_err(|error| format!("Failed to join the media source frontmost task: {error}"))
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::media_control::get_media_state,
            crate::media_control::get_audio_level,
            crate::media_control::media_play_pause,
            crate::media_control::media_next,
            crate::media_control::media_previous,
            crate::media_control::media_toggle_shuffle,
            crate::media_control::media_cycle_repeat,
            crate::media_control::media_seek,
            crate::media_control::media_set_volume,
            crate::media_control::get_custom_media_players,
            crate::media_control::add_custom_media_player,
            crate::media_control::remove_custom_media_player,
            crate::media_control::list_media_player_candidates,
            crate::media_control::get_media_source_app,
            crate::media_control::is_media_source_frontmost,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

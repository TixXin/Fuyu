mod host;

use std::sync::Arc;

use fuyu_kernel::{
    builtins,
    events::{EventSink, Target},
    media_control::{
        execute_media_command_in, is_source_frontmost_in, players, read_audio_level_in,
        read_media_state_in, read_source_app_in, seek_media_in, service, set_media_volume_in,
        AudioLevel, MediaCommand, MediaSourceApp, MediaState,
    },
};
use serde_json::Value;
use tauri::Manager;

pub use fuyu_kernel::media_control::CustomMediaPlayer;
pub(crate) use fuyu_kernel::media_control::{is_enabled, pause_if_playing, PLUGIN_ID};

struct ShellEvents;

impl EventSink for ShellEvents {
    fn send(&self, target: Target, name: &str, payload: Value) {
        crate::kernel::send(target, name, payload);
    }
}

#[cfg(debug_assertions)]
pub(crate) mod dev_override {
    pub(crate) use fuyu_kernel::media_control::dev_override::{
        set, DevMediaInput, LAB_SOURCE_APP,
    };

    pub(crate) fn emit_change(_app: &tauri::AppHandle, kind: &'static str) {
        fuyu_kernel::media_control::dev_override::emit_change(&super::ShellEvents, kind);
    }
}

pub(crate) fn init(app: &tauri::AppHandle) {
    let home = crate::home_dir::fuyu_home(app.path()).ok();
    let resource_dir = app.path().resource_dir().ok();
    fuyu_kernel::media_control::init(home.as_deref(), resource_dir, Arc::new(ShellEvents));
}

#[tauri::command]
pub async fn get_media_state(target: Option<String>) -> Result<MediaState, String> {
    tauri::async_runtime::spawn_blocking(move || read_media_state_in(builtins::global(), target))
        .await
        .map_err(|error| format!("Failed to join the media state task: {error}"))?
}

#[tauri::command]
pub async fn get_audio_level() -> Result<AudioLevel, String> {
    tauri::async_runtime::spawn_blocking(|| read_audio_level_in(builtins::global()))
        .await
        .map_err(|error| format!("Failed to join the audio level task: {error}"))?
}

#[tauri::command]
pub async fn media_play_pause(target: Option<String>) -> Result<MediaState, String> {
    run_media_command(MediaCommand::PlayPause, target).await
}

#[tauri::command]
pub async fn media_next(target: Option<String>) -> Result<MediaState, String> {
    run_media_command(MediaCommand::Next, target).await
}

#[tauri::command]
pub async fn media_previous(target: Option<String>) -> Result<MediaState, String> {
    run_media_command(MediaCommand::Previous, target).await
}

#[tauri::command]
pub async fn media_toggle_shuffle(target: Option<String>) -> Result<MediaState, String> {
    run_media_command(MediaCommand::ToggleShuffle, target).await
}

#[tauri::command]
pub async fn media_cycle_repeat(target: Option<String>) -> Result<MediaState, String> {
    run_media_command(MediaCommand::CycleRepeat, target).await
}

#[tauri::command]
pub async fn media_seek(
    position_ms: i64,
    target: Option<String>,
) -> Result<MediaState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        seek_media_in(builtins::global(), position_ms, target)
    })
    .await
    .map_err(|error| format!("Failed to join the media seek task: {error}"))?
}

#[tauri::command]
pub async fn media_set_volume(level: f32) -> Result<MediaState, String> {
    tauri::async_runtime::spawn_blocking(move || set_media_volume_in(builtins::global(), level))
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
    command: MediaCommand,
    target: Option<String>,
) -> Result<MediaState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        execute_media_command_in(builtins::global(), command, target)
    })
    .await
    .map_err(|error| format!("Failed to join the media command task: {error}"))?
}

#[tauri::command]
pub async fn get_media_source_app(source: String, icon: Option<bool>) -> Result<MediaSourceApp, String> {
    tauri::async_runtime::spawn_blocking(move || read_source_app_in(builtins::global(), &source, icon.unwrap_or(true)))
        .await
        .map_err(|error| format!("Failed to join the media source app task: {error}"))
}

#[tauri::command]
pub async fn is_media_source_frontmost(source: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        is_source_frontmost_in(builtins::global(), &source)
    })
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

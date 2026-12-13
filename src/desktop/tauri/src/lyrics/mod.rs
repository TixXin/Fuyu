mod apple_token;
mod host;
mod inflink;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

pub use fuyu_kernel::lyrics::*;
pub use inflink::InflinkState;

use crate::user_error::UserError;

const APPLE_TOKEN_EVENT: &str = "apple-music-token-changed";

struct DesktopPlatform;

impl fuyu_kernel::lyrics::platform::LyricsPlatform for DesktopPlatform {
    fn reqwest_proxy(&self) -> Result<Option<reqwest::Proxy>, UserError> {
        crate::system::updater::reqwest_proxy()
    }

    fn updater_proxy(&self) -> Option<String> {
        crate::system::updater::get_updater_proxy()
    }

    fn to_simplified(&self, text: &str) -> Option<String> {
        simplified(text)
    }

    fn encode_query_component(&self, value: &str) -> String {
        crate::plugin_kernel::plugin_windows::encode_query_component(value)
    }
}

#[cfg(windows)]
fn simplified(text: &str) -> Option<String> {
    crate::win32::chinese::to_simplified(text)
}

#[cfg(not(windows))]
fn simplified(_text: &str) -> Option<String> {
    None
}

pub(crate) fn read_apple_music_token() -> Result<Option<String>, UserError> {
    apple_token::read()
}

pub(crate) fn install_platform() {
    fuyu_kernel::lyrics::platform::install(std::sync::Arc::new(DesktopPlatform));
}

pub(crate) async fn find_with_platform(query: LyricsQuery, home: Result<std::path::PathBuf, String>) -> Result<Option<Lyrics>, String> {
    install_platform();
    fuyu_kernel::lyrics::find_lyrics(query, home, apple_token::read).await
}

#[tauri::command]
pub async fn get_lyrics(app: AppHandle, query: LyricsQuery) -> Result<Option<Lyrics>, String> {
    find_with_platform(query, crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())).await
}

#[tauri::command]
pub async fn get_inflink_state(check_latest: bool) -> Result<InflinkState, String> {
    inflink::state(check_latest).await
}

#[tauri::command]
pub async fn install_inflink() -> Result<InflinkState, crate::user_error::UserError> {
    inflink::install().await
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppleTokenChanged {
    saved: bool,
}

#[tauri::command]
pub async fn has_apple_music_token() -> Result<bool, UserError> {
    let token = tauri::async_runtime::spawn_blocking(apple_token::read)
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))??;
    Ok(token.is_some())
}

#[tauri::command]
pub async fn save_apple_music_token(app: AppHandle, token: String) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || apple_token::save(&token))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))??;
    let _ = app.emit(APPLE_TOKEN_EVENT, AppleTokenChanged { saved: true });
    Ok(())
}

#[tauri::command]
pub async fn delete_apple_music_token(app: AppHandle) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(apple_token::delete)
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))??;
    let _ = app.emit(APPLE_TOKEN_EVENT, AppleTokenChanged { saved: false });
    Ok(())
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::lyrics::get_lyrics,
            crate::lyrics::get_inflink_state,
            crate::lyrics::install_inflink,
            crate::lyrics::has_apple_music_token,
            crate::lyrics::save_apple_music_token,
            crate::lyrics::delete_apple_music_token,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    use super::*;

    #[cfg(windows)]
    fn found(lrc: &str, translation: Option<&str>) -> fuyu_kernel::lyrics::FoundLyrics {
        fuyu_kernel::lyrics::FoundLyrics { lrc: lrc.into(), translation: translation.map(Into::into) }
    }

    #[cfg(windows)]
    #[test]
    fn traditional_lyrics_are_shown_simplified_for_a_track_named_in_simplified() {
        let lrc = "[00:31.50] 劃一根火柴 將慵倦的夜點亮";
        install_platform();
        let shown = for_display("lrclib", found(lrc, Some("[00:31.50] 劃一根火柴 將慵倦的夜點亮")), "余香", "张小九");
        assert_eq!(shown.lrc, "[00:31.50] 划一根火柴 将慵倦的夜点亮");
        assert_eq!(shown.translation.as_deref(), Some("[00:31.50] 划一根火柴 将慵倦的夜点亮"));
        assert_eq!(for_display("lrclib", found(lrc, None), "餘香", "張小九").lrc, lrc);
    }

}

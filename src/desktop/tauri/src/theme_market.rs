pub(crate) use fuyu_kernel::theme_market::*;
use plugin_base::host_service;
use serde_json::Value;
use tauri::{AppHandle, Manager};

fn plugin_themes(app: &AppHandle) -> Vec<Value> {
    let Ok(home) = crate::home_dir::fuyu_home(app.path()) else {
        return Vec::new();
    };
    let plugins_root = home.join(PLUGINS_V3_DIR);
    let disabled = crate::plugin_kernel::builtins::read_disabled(&plugins_root.join(PLUGINS_YML));
    scan_plugin_themes_in(&plugins_root, &disabled)
}

#[cfg(windows)]
fn system_prefers_dark() -> bool {
    crate::win32::registry::read_u32(
        windows::Win32::System::Registry::HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    )
    .is_none_or(|value| value == 0)
}

#[cfg(target_os = "macos")]
fn system_prefers_dark() -> bool {
    std::process::Command::new("defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output()
        .ok()
        .is_some_and(|output| output.status.success() && String::from_utf8_lossy(&output.stdout).trim().eq_ignore_ascii_case("dark"))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_prefers_dark() -> bool {
    true
}

#[host_service("appearance.current")]
fn host_current_appearance() -> HostAppearance {
    let settings = crate::kernel::settings();
    appearance_from_settings(
        settings.text("fuyu-settings"),
        system_prefers_dark,
        crate::system::accent_color::get_windows_accent_color,
        cfg!(target_os = "macos"),
    )
}

#[tauri::command]
pub async fn get_theme_market(app: AppHandle) -> Result<ThemeMarket, String> {
    let local = plugin_themes(&app);
    let downloaded = download_themes(concat!("Fuyu/", env!("CARGO_PKG_VERSION"))).await?;
    let copy = crate::home_dir::fuyu_home(app.path()).ok().map(|home| home.join(THEMES_COPY_FILE));
    market_with_plugin_themes(downloaded.map_err(|failed| format!("Could not download themes.json: {}", failed.summary())), local, copy.as_deref(), chrono::Utc::now().timestamp_millis())
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::theme_market::get_theme_market,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

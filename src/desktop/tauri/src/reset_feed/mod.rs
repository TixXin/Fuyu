pub use fuyu_kernel::reset_feed::*;

use tauri::{AppHandle, Manager};

fn build_client() -> Result<reqwest::Client, String> {
    let config = crate::plugin_kernel::builtins::config("claude-usage");
    fuyu_kernel::reset_feed::client::build(&config, crate::translation::hooks().as_ref())
}

#[tauri::command]
pub async fn get_official_reset_feed(app: AppHandle) -> Result<ResetFeedSnapshot, String> {
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    fuyu_kernel::reset_feed::load_snapshot(home).await
}

pub(crate) async fn check_in_background(home: &std::path::Path) -> Result<ResetFeedCheckResult, String> {
    fuyu_kernel::reset_feed::check_in_home(home.to_path_buf(), false, build_client).await
}

#[tauri::command]
pub async fn check_official_reset_feed(
    app: AppHandle,
    force: Option<bool>,
) -> Result<ResetFeedCheckResult, String> {
    let manual = force.unwrap_or(false);
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    fuyu_kernel::reset_feed::check_in_home(home, manual, build_client).await
}

macro_rules! tauri_commands {
    ($cb:ident [$($done:tt)*] $($rest:ident);*) => {
        $cb!([$($done)*
            crate::reset_feed::get_official_reset_feed,
            crate::reset_feed::check_official_reset_feed,
        ] $($rest);*)
    };
}
pub(crate) use tauri_commands;

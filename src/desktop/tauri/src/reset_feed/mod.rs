pub use fuyu_kernel::reset_feed::*;

use tauri::{AppHandle, Manager};

fn build_client() -> Result<reqwest::Client, String> {
    let builder = reqwest::Client::builder()
        .timeout(fuyu_kernel::reset_feed::REQUEST_TIMEOUT)
        .redirect(reqwest::redirect::Policy::limited(3));
    let configured_proxy = crate::plugin_kernel::builtins::config("claude-usage")
        .get("proxy")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let builder = if let Some(raw_proxy) = configured_proxy {
        let normalized = if raw_proxy.contains("://") {
            raw_proxy
        } else {
            format!("http://{raw_proxy}")
        };
        match reqwest::Url::parse(&normalized)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https" | "socks5" | "socks5h"))
            .and_then(|url| reqwest::Proxy::all(url).ok())
        {
            Some(proxy) => builder.proxy(proxy),
            None => crate::system::proxy::apply_reqwest(builder)
                .map_err(|error| error.to_string())?,
        }
    } else {
        crate::system::proxy::apply_reqwest(builder).map_err(|error| error.to_string())?
    };
    builder
        .build()
        .map_err(|error| format!("Could not build HTTP client for reset feed: {error}"))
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

use std::{
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};

use tauri::{AppHandle, Emitter};

pub(crate) use fuyu_kernel::plugin_kernel::market_link::{find_in_args, PLUGIN_MARKET_INSTALL_EVENT};
#[cfg(windows)]
use fuyu_kernel::plugin_kernel::market_link::SCHEME;
#[cfg(target_os = "macos")]
use fuyu_kernel::plugin_kernel::market_link::parse_market_install_link;

const COLD_START_DELAY: Duration = Duration::from_millis(1500);
#[cfg(target_os = "macos")]
const COLD_START_WINDOW: Duration = Duration::from_secs(5);

static PENDING_INSTALL: Mutex<Option<String>> = Mutex::new(None);
#[cfg(target_os = "macos")]
static STARTED_AT: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

pub(crate) fn init() {
    #[cfg(target_os = "macos")]
    {
        let _ = STARTED_AT.get_or_init(std::time::Instant::now);
    }
    #[cfg(windows)]
    {
        if crate::dev_lane::lane().is_some() {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let command = format!("\"{}\" \"%1\"", exe.display());
        if let Err(error) = crate::win32::url_protocol::register(SCHEME, "Fuyu Protocol", &command) {
            eprintln!("could not register {SCHEME}:// protocol: {error}");
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn is_cold_start() -> bool {
    STARTED_AT.get().is_some_and(|at| at.elapsed() < COLD_START_WINDOW)
}

#[cfg(target_os = "macos")]
pub(crate) fn open_opened_urls(app: &AppHandle, urls: &[tauri::Url]) {
    if let Some(plugin) = urls.iter().find_map(|url| parse_market_install_link(url.as_str())) {
        open(app, plugin, is_cold_start());
    }
}

pub(crate) fn open(app: &AppHandle, plugin_name: String, cold_start: bool) {
    *PENDING_INSTALL.lock().unwrap_or_else(PoisonError::into_inner) = Some(plugin_name);
    let app = app.clone();
    let spawned = thread::Builder::new().name("plugin-market-link".into()).spawn(move || {
        if cold_start {
            thread::sleep(COLD_START_DELAY);
        }
        reveal_settings(&app, "pluginMarket", PLUGIN_MARKET_INSTALL_EVENT);
    });
    if let Err(error) = spawned {
        eprintln!("could not open a market link: {error}");
    }
}

pub(crate) fn reveal_settings(app: &AppHandle, section: &str, event: &str) {
    if let Err(error) = crate::settings_window::open_section(app, section) {
        eprintln!("could not open settings window for the {section} page: {error}");
        return;
    }
    let _ = app.emit_to(crate::settings_window::WINDOW_LABEL, event, ());
}

#[tauri::command]
pub(crate) fn take_pending_market_install() -> Option<String> {
    PENDING_INSTALL.lock().unwrap_or_else(PoisonError::into_inner).take()
}

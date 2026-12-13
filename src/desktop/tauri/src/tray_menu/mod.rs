pub(crate) mod card_view;
pub(crate) mod cards;
pub(crate) mod commands;
pub(crate) mod island_menu;
mod place;
mod window;

use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::{
    island::{self, entry::Reveal},
    plugin_kernel::view_ir::{is_safe_http_url, ViewActionDispatch},
    settings_window, translation,
};

pub(crate) use window::{hide, toggle, WINDOW_LABEL};

const STATE_EVENT: &str = "tray-menu-state";
const OPEN_PAGE_EVENT: &str = "tray-menu-open-page";
const PAGES: [&str; 5] = ["todo", "notes", "calendar", "file-shelf", "agent"];
const UPDATE_STAGES: [&str; 3] = ["available", "downloading", "ready"];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayMenuState {
    island_visible: bool,
    island_behind: bool,
    clipboard_paused: bool,
    translate_enabled: bool,
    screenshot_enabled: bool,
    version: String,
    update_available: Option<String>,
    platform: &'static str,
    commands: Vec<commands::TrayCommand>,
    cards: Vec<cards::TrayPluginCard>,
}

static LAST_PUSHED: Mutex<Option<TrayMenuState>> = Mutex::new(None);

fn update_available() -> Option<String> {
    let snapshot = serde_json::to_value(crate::system::update_runtime::updater_state()).ok()?;
    let stage = snapshot.get("stage")?.as_str()?;
    let version = snapshot.get("nextVersion")?.as_str()?;
    (UPDATE_STAGES.contains(&stage) && !version.is_empty()).then(|| version.to_string())
}

fn current(app: &AppHandle) -> TrayMenuState {
    TrayMenuState {
        island_visible: crate::tray::island_visible(app),
        island_behind: island::layer::behind(app),
        clipboard_paused: crate::clipboard_history::clipboard_capture_paused(),
        translate_enabled: translation::is_enabled(),
        screenshot_enabled: crate::screenshot::is_enabled(),
        version: app.package_info().version.to_string(),
        update_available: update_available(),
        platform: if cfg!(target_os = "macos") { "macos" } else { "windows" },
        commands: commands::listed(),
        cards: cards::listed(),
    }
}

pub(crate) fn push_state(app: &AppHandle) {
    if window::card_window(app).is_none() {
        return;
    }
    let next = current(app);
    let mut last = LAST_PUSHED.lock().unwrap_or_else(PoisonError::into_inner);
    if last.as_ref() == Some(&next) {
        return;
    }
    let _ = app.emit_to(WINDOW_LABEL, STATE_EVENT, &next);
    *last = Some(next);
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Action {
    ToggleIsland,
    RaiseIsland,
    Screenshot,
    ScreenshotDelayed(Option<u8>),
    Translate,
    Clipboard,
    ToggleClipboardPause,
    OpenPage(&'static str),
    OpenSettings(Option<String>),
    Update,
    Restart,
    Quit,
    Close,
    Command(String),
    CardAction { plugin: String, action_id: String },
}

fn parse_action(action: &str, arg: Option<&str>) -> Result<Action, String> {
    Ok(match action {
        "toggle_island" => Action::ToggleIsland,
        "raise_island" => Action::RaiseIsland,
        "screenshot" => Action::Screenshot,
        "screenshot_delayed" => {
            let seconds = match arg.map(str::trim).filter(|value| !value.is_empty()) {
                Some(raw) => {
                    let parsed = raw.parse::<u8>().map_err(|_| format!("Invalid screenshot delay: {raw}"))?;
                    if !matches!(parsed, 3 | 5 | 10) {
                        return Err(format!("Unsupported screenshot delay: {parsed}"));
                    }
                    Some(parsed)
                }
                None => None,
            };
            Action::ScreenshotDelayed(seconds)
        }
        "translate" => Action::Translate,
        "clipboard" => Action::Clipboard,
        "toggle_clipboard_pause" => Action::ToggleClipboardPause,
        "open_page" => {
            let page = arg.and_then(|arg| PAGES.iter().find(|page| **page == arg)).ok_or_else(|| format!("Unknown island page: {}", arg.unwrap_or("")))?;
            Action::OpenPage(page)
        }
        "open_settings" => {
            let section = arg.map(str::trim).filter(|value| !value.is_empty()).map(ToOwned::to_owned);
            Action::OpenSettings(section)
        }
        "update" => Action::Update,
        "restart" => Action::Restart,
        "quit" => Action::Quit,
        "close" => Action::Close,
        "command" => {
            let id = arg.filter(|id| !id.trim().is_empty()).ok_or_else(|| "Running a tray card command needs its id.".to_string())?;
            Action::Command(id.to_string())
        }
        "card_action" => {
            let raw = arg.filter(|value| !value.trim().is_empty()).ok_or_else(|| "Running a tray card action needs its target.".to_string())?;
            let (plugin, action_id) = raw
                .split_once('\n')
                .filter(|(plugin, action_id)| !plugin.trim().is_empty() && !action_id.trim().is_empty())
                .ok_or_else(|| "Invalid tray card action target.".to_string())?;
            Action::CardAction { plugin: plugin.to_string(), action_id: action_id.to_string() }
        }
        other => return Err(format!("Unknown tray card action: {other}")),
    })
}

fn keeps_card_open(action: &Action) -> bool {
    matches!(action, Action::ToggleIsland | Action::RaiseIsland | Action::ToggleClipboardPause)
}

fn open_settings(app: &AppHandle, section: Option<&str>) {
    let opened = match section {
        Some(section) => settings_window::open_section(app, section),
        None => settings_window::open(app),
    };
    if let Err(error) = opened {
        eprintln!("failed to open settings window: {error}");
    }
}

fn copy_text_native(text: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        if crate::macos::pasteboard::write_text(&text) {
            Ok(())
        } else {
            Err("Could not write text to the macOS pasteboard.".to_string())
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut clipboard = arboard::Clipboard::new().map_err(|error| format!("Could not open the clipboard: {error}"))?;
        clipboard.set_text(text).map_err(|error| format!("Could not write the clipboard: {error}"))
    }
}

fn dispatch_card_action(plugin: &str, dispatch: ViewActionDispatch) {
    match dispatch {
        ViewActionDispatch::Command { command, args } => commands::run_with_args(plugin, &command, args),
        ViewActionDispatch::Copy { text } => {
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(error) = copy_text_native(text) {
                    eprintln!("failed to copy tray card text: {error}");
                }
            });
        }
        ViewActionDispatch::OpenUrl { url } => {
            if !is_safe_http_url(&url) {
                return;
            }
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(error) = tauri_plugin_opener::open_url(&url, None::<&str>) {
                    eprintln!("failed to open tray card url: {error}");
                }
            });
        }
        _ => {}
    }
}

fn run(app: &AppHandle, action: Action) {
    if !keeps_card_open(&action) {
        hide(app);
    }
    match action {
        Action::ToggleIsland => crate::tray::toggle_island_from_card(app),
        Action::RaiseIsland => island::layer::bring_front(app),
        Action::Screenshot => crate::screenshot::start_from_tray(app),
        Action::ScreenshotDelayed(seconds) => crate::screenshot::start_delayed_from_tray(app, seconds),
        Action::Translate => translation::open_translator(app),
        Action::Clipboard => crate::clipboard_history::open_from_tray(),
        Action::ToggleClipboardPause => {
            crate::clipboard_history::actions::toggle_capture_pause();
            crate::tray::refresh_now(app);
        }
        Action::OpenPage(page) => {
            let _ = island::entry::open(app, Reveal::Show, OPEN_PAGE_EVENT, page);
        }
        Action::OpenSettings(section) => open_settings(app, section.as_deref()),
        Action::Update => open_settings(app, Some("updates")),
        Action::Restart => {
            settings_window::remember_bounds(app);
            app.restart();
        }
        Action::Quit => {
            settings_window::remember_bounds(app);
            app.exit(0);
        }
        Action::Close => {}
        Action::Command(id) => commands::run(&id),
        Action::CardAction { plugin, action_id } => {
            if let Some(dispatch) = cards::resolve_action(&plugin, &action_id) {
                dispatch_card_action(&plugin, dispatch);
            }
        }
    }
}

#[tauri::command]
pub async fn tray_menu_state(app: AppHandle) -> TrayMenuState {
    if commands::listed().is_empty() {
        commands::sync_from_host(&app);
    }
    let state = current(&app);
    *LAST_PUSHED.lock().unwrap_or_else(PoisonError::into_inner) = Some(state.clone());
    state
}

#[tauri::command]
pub async fn tray_menu_action(app: AppHandle, action: String, arg: Option<String>) -> Result<(), String> {
    let action = parse_action(&action, arg.as_deref())?;
    match &action {
        Action::Command(id) => {
            if !commands::knows(id) && !cards::knows(id) {
                return Err(format!("The tray card has no command {}.", id.replace('\n', " ")));
            }
        }
        Action::CardAction { plugin, action_id } => {
            if cards::resolve_action(plugin, action_id).is_none() {
                return Err(format!("The tray card for {plugin} has no action {action_id}."));
            }
        }
        _ => {}
    }
    run(&app, action);
    Ok(())
}

#[tauri::command]
pub async fn tray_menu_resize(app: AppHandle, width: f64, height: f64) -> Result<(), String> {
    window::resize(&app, width, height)
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::tray_menu::tray_menu_state,
            crate::tray_menu::tray_menu_action,
            crate::tray_menu::tray_menu_resize,
            crate::tray_menu::commands::tray_menu_set_commands,
            crate::tray_menu::island_menu::island_menu_open,
            crate::tray_menu::island_menu::island_menu_close,
            crate::tray_menu::island_menu::island_menu_rows,
            crate::tray_menu::island_menu::island_menu_action,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests {
    use super::{keeps_card_open, parse_action, Action};

    #[test]
    fn actions_parse_by_name_and_pages_are_checked() {
        assert_eq!(parse_action("toggle_island", None), Ok(Action::ToggleIsland));
        assert_eq!(parse_action("raise_island", None), Ok(Action::RaiseIsland));
        assert_eq!(parse_action("screenshot_delayed", None), Ok(Action::ScreenshotDelayed(None)));
        assert_eq!(parse_action("screenshot_delayed", Some("5")), Ok(Action::ScreenshotDelayed(Some(5))));
        assert!(parse_action("screenshot_delayed", Some("7")).is_err());
        assert_eq!(parse_action("open_page", Some("calendar")), Ok(Action::OpenPage("calendar")));
        assert_eq!(parse_action("open_page", Some("file-shelf")), Ok(Action::OpenPage("file-shelf")));
        assert!(parse_action("open_page", Some("settings")).is_err());
        assert!(parse_action("open_page", None).is_err());
        assert!(parse_action("format_disk", None).is_err());
        assert_eq!(parse_action("close", Some("ignored")), Ok(Action::Close));
        assert_eq!(parse_action("command", Some("@ann/give\nrefresh")), Ok(Action::Command("@ann/give\nrefresh".to_string())));
        assert!(parse_action("command", None).is_err());
        assert!(parse_action("command", Some(" ")).is_err());
        assert_eq!(parse_action("open_settings", None), Ok(Action::OpenSettings(None)));
        assert_eq!(parse_action("open_settings", Some("pluginSettings")), Ok(Action::OpenSettings(Some("pluginSettings".to_string()))));
        assert_eq!(parse_action("card_action", Some("@ann/give\nitem:a:copy")), Ok(Action::CardAction { plugin: "@ann/give".to_string(), action_id: "item:a:copy".to_string() }));
        assert!(parse_action("card_action", Some("@ann/give")).is_err());
    }

    #[test]
    fn only_switches_keep_the_card_open() {
        assert!(keeps_card_open(&Action::ToggleIsland));
        assert!(keeps_card_open(&Action::RaiseIsland));
        assert!(keeps_card_open(&Action::ToggleClipboardPause));
        for action in [
            Action::Screenshot,
            Action::Translate,
            Action::Clipboard,
            Action::OpenSettings(None),
            Action::Update,
            Action::Restart,
            Action::Quit,
            Action::Close,
            Action::Command("@ann/give\nrefresh".to_string()),
            Action::CardAction { plugin: "@ann/give".to_string(), action_id: "act".to_string() },
        ] {
            assert!(!keeps_card_open(&action));
        }
    }
}

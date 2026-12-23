use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use super::place::Rect;
use crate::island::{self, screen};

const ACTION_EVENT: &str = "island-menu-action";
const MAX_ROWS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandMenuRow {
    id: String,
    name: String,
    shown: bool,
    #[serde(default)]
    command: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandMenuBounds {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ActionPayload {
    action: &'static str,
    id: Option<String>,
}

static ROWS: Mutex<Option<Vec<IslandMenuRow>>> = Mutex::new(None);

pub(super) fn rows() -> Option<Vec<IslandMenuRow>> {
    ROWS.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub(crate) fn is_active() -> bool {
    ROWS.lock().unwrap_or_else(PoisonError::into_inner).is_some()
}

pub(super) fn forget() {
    *ROWS.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

pub(crate) fn should_hide_on_island_transition(was_expanded: bool, is_expanded: bool, was_tucked: bool, is_tucked: bool) -> bool {
    was_expanded != is_expanded || (!was_tucked && is_tucked)
}

pub(crate) fn hide_if_open(app: &AppHandle) -> bool {
    if !is_active() {
        return false;
    }
    forget();
    super::hide(app);
    true
}

fn flip(rows: &mut [IslandMenuRow], id: &str) -> bool {
    let Some(row) = rows.iter_mut().find(|row| row.id == id && !row.command) else {
        return false;
    };
    row.shown = !row.shown;
    true
}

fn on_screen(origin: (f64, f64), scale: f64, bounds: IslandMenuBounds) -> Option<Rect> {
    let values = [bounds.left, bounds.top, bounds.width, bounds.height, scale];
    if values.iter().any(|value| !value.is_finite()) || bounds.width <= 0.0 || bounds.height <= 0.0 || scale <= 0.0 {
        return None;
    }
    Some(Rect::new(origin.0 + bounds.left * scale, origin.1 + bounds.top * scale, bounds.width * scale, bounds.height * scale))
}

fn parse_action(action: &str) -> Result<&'static str, String> {
    match action {
        "toggle" => Ok("toggle"),
        "arrange" => Ok("arrange"),
        "resize" => Ok("resize"),
        "theme" => Ok("theme"),
        "settings" => Ok("settings"),
        "command" => Ok("command"),
        other => Err(format!("Unknown island menu action: {other}")),
    }
}

#[tauri::command]
pub async fn island_menu_open(app: AppHandle, rows: Vec<IslandMenuRow>, bounds: IslandMenuBounds) -> Result<(), String> {
    let window = island::main_window(&app)?;
    let origin = screen::window_position(&window)?;
    let scale = screen::window_scale(&window)?;
    let rect = on_screen((f64::from(origin.x), f64::from(origin.y)), scale, bounds).ok_or_else(|| "The island bounds must be positive.".to_string())?;
    *ROWS.lock().unwrap_or_else(PoisonError::into_inner) = Some(rows.into_iter().take(MAX_ROWS).collect());
    super::window::open_beside_island(&app, rect);
    Ok(())
}

#[tauri::command]
pub async fn island_menu_close(app: AppHandle) -> Result<(), String> {
    hide_if_open(&app);
    Ok(())
}

#[tauri::command]
pub async fn island_menu_rows() -> Option<Vec<IslandMenuRow>> {
    rows()
}

fn payload(action: &'static str, id: Option<String>) -> ActionPayload {
    let id = id.filter(|_| matches!(action, "toggle" | "command"));
    ActionPayload { action, id }
}

#[tauri::command]
pub async fn island_menu_action(app: AppHandle, action: String, id: Option<String>) -> Result<(), String> {
    let action = parse_action(&action)?;
    if action == "toggle" {
        let id = id.as_deref().ok_or_else(|| "Toggling an island menu row needs its id.".to_string())?;
        let mut rows = ROWS.lock().unwrap_or_else(PoisonError::into_inner);
        if !rows.as_mut().is_some_and(|rows| flip(rows, id)) {
            return Err(format!("The island menu has no row {id}."));
        }
    } else {
        super::hide(&app);
    }
    island::entry::open(&app, island::entry::Reveal::AsIs, ACTION_EVENT, payload(action, id))
}

#[cfg(test)]
mod tests {
    use super::{flip, forget, is_active, on_screen, parse_action, payload, should_hide_on_island_transition, IslandMenuBounds, IslandMenuRow, Rect, ROWS};

    fn row(id: &str, shown: bool) -> IslandMenuRow {
        IslandMenuRow { id: id.to_string(), name: id.to_string(), shown, command: false }
    }

    #[test]
    fn toggling_flips_only_the_named_row() {
        let mut rows = vec![row("mail", true), row("music", false)];
        assert!(flip(&mut rows, "music"));
        assert_eq!(rows, vec![row("mail", true), row("music", true)]);
        assert!(!flip(&mut rows, "missing"));
        let mut commands = vec![IslandMenuRow { command: true, ..row("@ann/give\nrefresh", false) }];
        assert!(!flip(&mut commands, "@ann/give\nrefresh"), "a plugin command is run, not switched");
    }

    #[test]
    fn only_rows_and_commands_carry_an_id() {
        for action in ["toggle", "command"] {
            assert_eq!(payload(action, Some("mail".to_string())).id.as_deref(), Some("mail"));
        }
        for action in ["arrange", "resize", "theme", "settings"] {
            assert_eq!(payload(action, Some("mail".to_string())).id, None, "{action} takes nothing from the page");
        }
    }

    #[test]
    fn rows_from_the_island_may_leave_out_the_command_flag() {
        let parsed: IslandMenuRow = serde_json::from_str(r#"{"id":"mail","name":"mail","shown":true}"#).unwrap();
        assert_eq!(parsed, row("mail", true));
    }

    #[test]
    fn page_bounds_become_screen_units_from_the_window_origin() {
        let bounds = IslandMenuBounds { left: 10.0, top: 96.0, width: 200.0, height: 32.0 };
        assert_eq!(on_screen((800.0, 950.0), 1.5, bounds), Some(Rect::new(815.0, 1094.0, 300.0, 48.0)));
        assert_eq!(on_screen((0.0, 0.0), 1.0, IslandMenuBounds { width: 0.0, ..bounds }), None);
        assert_eq!(on_screen((0.0, 0.0), f64::NAN, bounds), None);
    }

    #[test]
    fn only_known_actions_are_accepted() {
        assert_eq!(parse_action("toggle"), Ok("toggle"));
        assert_eq!(parse_action("arrange"), Ok("arrange"));
        assert_eq!(parse_action("resize"), Ok("resize"));
        assert_eq!(parse_action("theme"), Ok("theme"));
        assert_eq!(parse_action("settings"), Ok("settings"));
        assert_eq!(parse_action("command"), Ok("command"));
        assert!(parse_action("quit").is_err());
    }

    #[test]
    fn island_transition_rules_cover_collapse_expand_and_tuck_without_touching_steady_state() {
        assert!(should_hide_on_island_transition(true, false, false, false));
        assert!(should_hide_on_island_transition(false, true, false, false));
        assert!(should_hide_on_island_transition(false, false, false, true));
        assert!(!should_hide_on_island_transition(false, false, false, false));
        assert!(!should_hide_on_island_transition(true, true, false, false));
        assert!(!should_hide_on_island_transition(false, false, true, false));
    }

    #[test]
    fn active_flag_tracks_island_menu_rows_independently_of_system_tray() {
        forget();
        assert!(!is_active());
        *ROWS.lock().unwrap() = Some(vec![row("todo", true)]);
        assert!(is_active());
        forget();
        assert!(!is_active());
    }
}

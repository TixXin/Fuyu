use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::island;

const RUN_EVENT: &str = "tray-menu-command";
const MAX_COMMANDS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayCommand {
    pub(crate) id: String,
    pub(crate) name: String,
}

static COMMANDS: Mutex<Vec<TrayCommand>> = Mutex::new(Vec::new());

pub(super) fn listed() -> Vec<TrayCommand> {
    COMMANDS.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub(super) fn knows(id: &str) -> bool {
    COMMANDS.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|command| command.id == id)
}

fn keep(commands: Vec<TrayCommand>) -> Vec<TrayCommand> {
    let mut kept: Vec<TrayCommand> = Vec::new();
    for command in commands {
        if kept.len() == MAX_COMMANDS {
            break;
        }
        if command.id.trim().is_empty() || command.name.trim().is_empty() || kept.iter().any(|seen| seen.id == command.id) {
            continue;
        }
        kept.push(command);
    }
    kept
}

fn replace(next: Vec<TrayCommand>) -> bool {
    let mut current = COMMANDS.lock().unwrap_or_else(PoisonError::into_inner);
    if *current == next {
        return false;
    }
    *current = next;
    true
}

pub(crate) fn run(app: &AppHandle, id: &str) {
    crate::webview_memory::wake(app, island::WINDOW_LABEL);
    if let Err(error) = app.emit_to(island::WINDOW_LABEL, RUN_EVENT, id) {
        eprintln!("failed to hand the tray command {} to the island: {error}", id.replace('\n', " "));
    }
}

#[tauri::command]
pub async fn tray_menu_set_commands(app: AppHandle, commands: Vec<TrayCommand>) {
    let next = keep(commands);
    if !replace(next.clone()) {
        return;
    }
    crate::tray::set_native_commands(&app, &next);
    super::push_state(&app);
}

#[cfg(test)]
mod tests {
    use super::{keep, TrayCommand, MAX_COMMANDS};

    fn command(id: &str, name: &str) -> TrayCommand {
        TrayCommand { id: id.to_string(), name: name.to_string() }
    }

    #[test]
    fn the_card_keeps_named_commands_once_and_at_most_eight() {
        let kept = keep(vec![command("@ann/give\nrefresh", "Refresh"), command("", "No id"), command("@ann/give\nmute", " "), command("@ann/give\nrefresh", "Again")]);
        assert_eq!(kept, vec![command("@ann/give\nrefresh", "Refresh")]);
        let many = (0..12).map(|at| command(&format!("@ann/give\n{at}"), "Run")).collect();
        let kept = keep(many);
        assert_eq!(kept.len(), MAX_COMMANDS);
        assert_eq!(kept.last().map(|command| command.id.as_str()), Some("@ann/give\n7"));
    }
}

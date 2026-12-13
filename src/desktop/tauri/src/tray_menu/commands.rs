use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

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

fn split(id: &str) -> Option<(&str, &str)> {
    id.split_once('\n').filter(|(plugin, command)| !plugin.is_empty() && !command.is_empty())
}

pub(crate) fn run(id: &str) {
    let Some((plugin, command)) = split(id) else {
        eprintln!("the tray command {} names no plugin", id.replace('\n', " "));
        return;
    };
    run_with_args(plugin, command, None);
}

pub(crate) fn run_with_args(plugin: &str, command: &str, args: Option<serde_json::Value>) {
    let (plugin, command) = (plugin.to_owned(), command.to_owned());
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = crate::plugin_kernel::host_service_call::run_command(&plugin, &command, args) {
            eprintln!("failed to run tray command {plugin}:{command}: {error}");
        }
    });
}

fn apply(app: &AppHandle, commands: Vec<TrayCommand>) {
    let next = keep(commands);
    if !replace(next.clone()) {
        return;
    }
    crate::tray::set_native_commands(app, &next);
    super::push_state(app);
}

pub(crate) fn sync_from_host(app: &AppHandle) {
    let app = app.clone();
    let _ = std::thread::Builder::new().name("tray-commands-sync".into()).spawn(move || {
        let locale = crate::kernel::locale().code();
        if let Ok(commands) = crate::plugin_kernel::host_service_call::list_tray_commands(locale) {
            apply(&app, commands);
        }
    });
}

#[tauri::command]
pub async fn tray_menu_set_commands(app: AppHandle, commands: Vec<TrayCommand>) {
    apply(&app, commands);
}

#[cfg(test)]
mod tests {
    use super::{keep, split, TrayCommand, MAX_COMMANDS};

    fn command(id: &str, name: &str) -> TrayCommand {
        TrayCommand { id: id.to_string(), name: name.to_string() }
    }

    #[test]
    fn a_tray_command_names_its_plugin_and_command() {
        assert_eq!(split("@ann/give\nrefresh"), Some(("@ann/give", "refresh")));
        for id in ["refresh", "@ann/give\n", "\nrefresh", ""] {
            assert_eq!(split(id), None, "{id}");
        }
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

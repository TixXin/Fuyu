mod plan;
#[cfg(test)]
mod tests;

use std::sync::{Mutex, OnceLock, PoisonError};

use tauri::{AppHandle, Listener};

use crate::{
    kernel::{DESKTOP_WIDGETS_KEY, SIDE_DOCKS_KEY},
    plugin_kernel::builtins,
    side_dock::geometry::SideDockEdge,
};
use plan::{Applied, Inputs, Step};

static APP: OnceLock<AppHandle> = OnceLock::new();
static APPLIED: OnceLock<Mutex<Applied>> = OnceLock::new();

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    app.listen_any(builtins::CHANGED_EVENT, |_| refresh());
    refresh();
}

pub(crate) fn refresh() {
    let Some(app) = APP.get().cloned() else {
        return;
    };
    tauri::async_runtime::spawn_blocking(move || reconcile(&app));
}

fn island_side() -> Option<SideDockEdge> {
    if !crate::kernel::shell::island_open() {
        return None;
    }
    crate::island::docked_side()
}

fn reconcile(app: &AppHandle) {
    let mut applied = APPLIED.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner);
    let settings = crate::kernel::settings();
    let desktop_widgets_builtin = builtins::is_feature_enabled(crate::desktop_widgets::PLUGIN_ID);
    let inputs = Inputs {
        side_docks: settings.text(SIDE_DOCKS_KEY),
        desktop_widgets: desktop_widgets_builtin
            .then(|| settings.text(DESKTOP_WIDGETS_KEY))
            .flatten(),
        desktop_widgets_builtin,
        island_side: island_side(),
        quiet: crate::kernel::shell::game_quiet(),
        taskbar_lyrics: builtins::is_enabled(crate::media_control::PLUGIN_ID) && crate::kernel::taskbar_lyrics_on(),
    };
    for step in applied.steps(&inputs) {
        if let Err(error) = run(app, step) {
            eprintln!("could not update a companion window: {error}");
        }
    }
}

fn run(app: &AppHandle, step: Step) -> Result<(), String> {
    match step {
        Step::SyncDock { edge, enabled, width, height, along } => crate::side_dock::sync(app, edge, enabled, width, height, along),
        Step::ShowDock { edge, visible } => crate::side_dock::set_visible(app, edge, visible),
        Step::Widgets(widgets) => crate::desktop_widgets::set_enabled(app.clone(), widgets.open, widgets.monitor_key, Some(widgets.monitor_keys))
            .map_err(|error| error.to_string()),
        Step::DesktopLayer { enabled } => {
            crate::plugin_kernel::plugin_windows::sync_desktop_layer_enabled(app, enabled);
            if enabled {
                crate::desktop_widgets::ensure_desktop_layer_watch(app);
            } else {
                crate::desktop_widgets::notify_desktop_layer_watch();
            }
            Ok(())
        }
        Step::TaskbarLyrics { open } => crate::taskbar_lyrics::set_open(app, open),
    }
}

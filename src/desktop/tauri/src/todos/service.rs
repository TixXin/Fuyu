use std::{
    collections::BTreeSet,
    sync::{Arc, OnceLock},
    time::Duration,
};

use serde_json::Value;
use tauri::{AppHandle, Manager};

pub use fuyu_kernel::todos::service::{AppliedTodosChange, TodosChange};
#[cfg(test)]
pub(crate) use fuyu_kernel::todos::service::{
    apply_loaded, call_on_loaded, changed_fields, complete_todo_loaded, load_existing_file, patched, rollover_loaded,
    rollover_with_export_loaded, without_conflicts, Loaded, OutsideChanges,
};
use fuyu_kernel::{
    commands::{CommandContext, CommandError},
    events::{EventSink, Target},
    reminders::ReminderSink,
    runtime::{Kernel, KernelEnv, KernelHooks},
    settings_file::SyncedChange,
    todos::{calls::CallError, model::TodosData, service::TodoConfig},
};

use crate::{
    desktop_widgets::geometry::is_desktop_widgets_label,
    island,
    kernel,
    plugin_kernel::builtins,
    side_dock::geometry::SideDockEdge,
};

const COMPLETE_SOUND: &[u8] = include_bytes!("../../../ui/assets/sounds/thumb-piano/complete.wav");

static KERNEL: OnceLock<Kernel> = OnceLock::new();

struct ShellEvents;

impl EventSink for ShellEvents {
    fn send(&self, target: Target, name: &str, payload: Value) {
        kernel::send(target, name, payload);
    }
}

struct ShellHooks;

impl KernelHooks for ShellHooks {
    fn is_feature_enabled(&self, feature_id: &str) -> bool {
        builtins::is_enabled(feature_id)
    }

    fn notify_sync_change(&self) {
        crate::sync::notify_local_change();
    }

    fn notify_synced_settings(&self, changes: &[SyncedChange]) {
        if let Some(app) = crate::kernel::shell::app_handle() {
            crate::settings_file::tell_a_window(app, changes);
        }
    }

    fn play_completion_sound(&self) {
        let _ = crate::platform::sound::play(COMPLETE_SOUND);
    }

    fn shortcut_problem(&self) -> Option<&'static str> {
        super::shortcut::problem()
    }

    fn read_apple_music_token(&self) -> Result<Option<String>, crate::user_error::UserError> {
        crate::lyrics::read_apple_music_token()
    }

    fn apply_proxy(&self, client: reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, crate::user_error::UserError> {
        crate::translation::ShellHooks.apply_proxy(client)
    }

    fn translation_secret(&self, provider_id: &str) -> Result<Option<String>, crate::user_error::UserError> {
        crate::translation::ShellHooks.translation_secret(provider_id)
    }

    fn has_translation_secret(&self, provider_id: &str) -> Result<bool, crate::user_error::UserError> {
        crate::translation::ShellHooks.has_translation_secret(provider_id)
    }

    fn translation_address(&self) -> Result<Option<String>, crate::user_error::UserError> {
        crate::translation::ShellHooks.translation_address()
    }
}

pub(crate) fn shell_env(hooks: Arc<dyn KernelHooks>) -> KernelEnv {
    let outlet = Arc::clone(fuyu_kernel::outlet::global());
    let env = KernelEnv::new(
        Arc::new(ShellEvents),
        fuyu_kernel::settings::global_reader(),
        Arc::clone(&outlet) as Arc<dyn ReminderSink>,
        hooks,
    )
    .with_builtins(Arc::clone(fuyu_kernel::builtins::global()))
    .with_outlet(outlet);
    match fuyu_kernel::settings::try_global() {
        Some(hub) => env.with_settings_hub(Arc::clone(hub)),
        None => env,
    }
}

fn kernel_instance() -> Result<&'static Kernel, String> {
    KERNEL
        .get()
        .ok_or_else(|| "The todo store is not initialized.".to_string())
}

pub(crate) fn init(app: &AppHandle) -> Result<(), String> {
    if KERNEL.get().is_some() {
        return Ok(());
    }
    let dir = crate::home_dir::fuyu_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    let app_data = app.path().app_data_dir().ok();
    let legacy_save_dir = crate::system::todo_export::legacy_default_directory()
        .ok()
        .map(|path| path.to_string_lossy().to_string());
    let default_save_dir = app_data
        .as_deref()
        .and_then(|data| crate::system::todo_export::default_directory_for(&dir, data).ok())
        .map(|path| path.to_string_lossy().to_string());
    let config = TodoConfig {
        dir,
        legacy_save_dir,
        default_save_dir,
        app_version: app.package_info().version.to_string(),
    };
    let instance = Kernel::new(config, shell_env(Arc::new(ShellHooks)))?;
    let _ = KERNEL.set(instance);
    Ok(())
}

pub(crate) fn hears_todo_changes(label: &str, caller: Option<&str>) -> bool {
    let todo_window = label == island::WINDOW_LABEL
        || label == SideDockEdge::Left.label()
        || label == SideDockEdge::Right.label()
        || is_desktop_widgets_label(label);
    todo_window && caller != Some(label)
}

pub(crate) fn forward(app: &AppHandle, name: &str, params: Value, caller: Option<String>) -> Result<Value, String> {
    init(app)?;
    let ctx = CommandContext { caller };
    kernel_instance()?
        .call_with(name, params, &ctx)
        .map_err(|error| error.message)
}

pub(crate) async fn forward_blocking(
    app: &AppHandle,
    name: &'static str,
    params: Value,
    caller: Option<String>,
) -> Result<Value, String> {
    init(app)?;
    let ctx = CommandContext { caller };
    tauri::async_runtime::spawn_blocking(move || {
        kernel_instance()?
            .call_with(name, params, &ctx)
            .map_err(|error| error.message)
    })
    .await
    .map_err(|error| format!("The todo command task failed: {error}"))?
}

pub(crate) fn forward_uninitialized_or(name: &str, params: Value, fallback: impl FnOnce() -> Value) -> Value {
    match KERNEL.get() {
        Some(instance) => instance.call(name, params).unwrap_or_else(|_| fallback()),
        None => fallback(),
    }
}

pub(crate) fn call_command(name: &str, params: Value) -> Result<Value, CommandError> {
    let instance = KERNEL
        .get()
        .ok_or_else(|| CommandError::failed(format!("{name}: The todo store is not initialized.")))?;
    instance.call(name, params)
}

pub(crate) fn try_kernel() -> Option<&'static Kernel> {
    KERNEL.get()
}

pub(crate) fn start_worker() {
    if let Some(instance) = KERNEL.get() {
        instance.start_workers();
    }
}

pub(crate) fn wake_worker() {
    if let Some(instance) = KERNEL.get() {
        instance.todos().wake_worker();
    }
}

pub(crate) fn settings_changed(keys: &BTreeSet<&'static str>) {
    if let Some(instance) = KERNEL.get() {
        instance.todos().settings_changed(keys);
    }
}

pub(crate) fn complete_from_reminder(id: &str) -> bool {
    KERNEL
        .get()
        .is_some_and(|instance| instance.todos().complete_from_reminder(id))
}

pub(crate) fn wait_until_decided(timeout: Duration) -> bool {
    KERNEL
        .get()
        .is_some_and(|instance| instance.todos().wait_until_decided(timeout))
}

pub(crate) fn call(method: &str, params: &Value) -> Option<Result<Value, CallError>> {
    KERNEL.get()?.todos().call(method, params)
}

pub(crate) fn for_sync() -> Option<(u64, TodosData)> {
    KERNEL.get()?.todos().for_sync()
}

pub(crate) fn service_for_sync() -> Result<Arc<fuyu_kernel::todos::service::TodoService>, String> {
    kernel_instance().map(|instance| Arc::clone(instance.todos()))
}

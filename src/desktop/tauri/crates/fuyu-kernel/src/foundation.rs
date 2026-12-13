use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use fuyu_base::user_error::UserError;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    background::BackgroundSettings,
    builtins::BuiltinPlugin,
    commands::{CommandError, CommandTable},
    events::Target,
    notice_pause::{self, NoticePause},
    outlet::{IslandReminders, World},
    reminders::{Reminder, ReminderAction},
    runtime::KernelEnv,
    settings::Settings,
    settings_file::{
        self, Commit, HostSettingValue, KeyWrite, SavedSettings, SettingChange, Switches,
    },
    todos::service::TodoService,
};

pub const REMINDER_ACTION_EVENT: &str = "island-reminder-action";

pub struct FoundationService {
    dir: PathBuf,
    env: KernelEnv,
}

impl FoundationService {
    pub fn new(dir: PathBuf, env: KernelEnv) -> Self {
        Self { dir, env }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn env(&self) -> &KernelEnv {
        &self.env
    }

    fn switches(&self) -> Option<Switches> {
        self.env
            .builtins
            .snapshot_switches()
            .map(|(plugins, messages)| Switches { plugins, messages })
    }

    pub fn read_settings_file(&self) -> Result<Option<String>, String> {
        settings_file::read_file_in(&self.dir)
    }

    pub fn keep_original_settings(&self, local_storage: &str) -> Result<(), String> {
        settings_file::keep_original_in(&self.dir, local_storage)
    }

    pub fn save_settings_changes(
        &self,
        changes: &[SettingChange],
        complete: bool,
    ) -> Result<SavedSettings, String> {
        let writing = settings_file::lock();
        let switches = self.switches();
        let Commit { saved, written } =
            settings_file::store::commit(&self.dir, changes, complete, switches.as_ref())?;
        let Some(text) = written else {
            return Ok(saved);
        };
        let change = self
            .env
            .settings_hub
            .as_ref()
            .and_then(|hub| hub.replace_settings(Settings::parse(&text)));
        drop(writing);
        self.env.hooks.notify_sync_change();
        if let (Some(hub), Some(change)) = (self.env.settings_hub.as_ref(), change.as_ref()) {
            hub.announce(change);
        }
        Ok(saved)
    }

    pub fn read_mirror_key(&self, key: &str) -> Result<HostSettingValue, CommandError> {
        let key = settings_file::require_mirror_key(key)
            .map_err(|message| CommandError::new("forbidden", message, Some(403)))?;
        let value = settings_file::read_key_in(&self.dir, key).map_err(CommandError::failed)?;
        Ok(HostSettingValue { value })
    }

    pub fn write_mirror_key(
        &self,
        key: &str,
        before: Option<String>,
        after: Option<String>,
    ) -> Result<HostSettingValue, CommandError> {
        let key = settings_file::require_mirror_key(key)
            .map_err(|message| CommandError::new("forbidden", message, Some(403)))?;
        let writing = settings_file::lock();
        let switches = self.switches();
        let KeyWrite {
            committed,
            previous,
            written,
        } = settings_file::write_key_unlocked(&self.dir, key, before, after, switches.as_ref())
            .map_err(CommandError::failed)?;
        let Some(text) = written else {
            return Ok(HostSettingValue { value: committed });
        };
        let change = self
            .env
            .settings_hub
            .as_ref()
            .and_then(|hub| hub.replace_settings(Settings::parse(&text)));
        drop(writing);
        self.env.hooks.notify_sync_change();
        if let (Some(hub), Some(change)) = (self.env.settings_hub.as_ref(), change.as_ref()) {
            hub.announce(change);
        }
        if let Some(value) = committed.as_ref() {
            self.env
                .hooks
                .notify_synced_settings(&[(key.to_owned(), previous, Value::String(value.clone()))]);
        }
        Ok(HostSettingValue { value: committed })
    }

    pub fn background_settings(&self) -> BackgroundSettings {
        self.env.settings.read::<BackgroundSettings>()
    }

    pub fn get_builtin_plugins(&self) -> Vec<BuiltinPlugin> {
        self.env.builtins.list()
    }

    pub fn set_builtin_plugin_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> Result<Vec<BuiltinPlugin>, UserError> {
        let plugins = self.env.builtins.switch(id, enabled)?;
        let _ = self.save_settings_changes(&[], false);
        Ok(plugins)
    }

    pub fn set_builtin_plugin_config(
        &self,
        id: &str,
        key: &str,
        value: Option<Value>,
    ) -> Result<Vec<BuiltinPlugin>, UserError> {
        let plugins = self.env.builtins.configure(id, key, value)?;
        let _ = self.save_settings_changes(&[], false);
        Ok(plugins)
    }

    pub fn push_island_reminder(&self, reminder: Reminder) {
        self.env.reminders.push(reminder);
    }

    pub fn set_notice_pause(&self, pause: Option<NoticePause>) -> Result<(), String> {
        if let Some(outlet) = self.env.outlet.as_ref() {
            if !outlet.set_pause(pause.clone()) {
                return Ok(());
            }
        }
        notice_pause::save(&self.dir, pause.as_ref())
    }

    pub fn get_island_reminders(&self, world: World) -> IslandReminders {
        self.env
            .outlet
            .as_ref()
            .map(|outlet| outlet.view(world))
            .unwrap_or_default()
    }

    pub fn act_on_island_reminder(
        &self,
        id: &str,
        action: ReminderAction,
        todos: Option<&TodoService>,
    ) -> bool {
        let Some(outlet) = self.env.outlet.as_ref() else {
            return false;
        };
        let acted = outlet.act(id, action);
        if acted {
            if action == ReminderAction::Complete {
                if let Some(todos) = todos {
                    todos.complete_from_reminder(id);
                }
            }
            self.env.events.send(
                Target::Window("main"),
                REMINDER_ACTION_EVENT,
                json!({ "id": id, "action": action }),
            );
        }
        acted
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmptyParams {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeepOriginalSettingsParams {
    local_storage: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveSettingsChangesParams {
    changes: Vec<SettingChange>,
    complete: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReadSettingKeyParams {
    key: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WriteSettingKeyParams {
    key: String,
    #[serde(default)]
    before: Option<String>,
    #[serde(default)]
    after: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetBuiltinEnabledParams {
    id: String,
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetBuiltinConfigParams {
    id: String,
    key: String,
    #[serde(default)]
    value: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushIslandReminderParams {
    reminder: Reminder,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetNoticePauseParams {
    #[serde(default)]
    pause: Option<NoticePause>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GetIslandRemindersParams {
    #[serde(default)]
    island_open: Option<bool>,
    #[serde(default)]
    covered: bool,
    #[serde(default)]
    quiet: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActOnIslandReminderParams {
    id: String,
    action: ReminderAction,
}

pub fn register_commands(
    table: &mut CommandTable,
    service: Arc<FoundationService>,
    todos: Option<Arc<TodoService>>,
) -> Result<(), String> {
    let svc = Arc::clone(&service);
    table.register_typed("read_settings_file", move |_: EmptyParams, _| {
        svc.read_settings_file().map_err(CommandError::failed)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed(
        "keep_original_settings",
        move |params: KeepOriginalSettingsParams, _| {
            svc.keep_original_settings(&params.local_storage)
                .map_err(CommandError::failed)
        },
    )?;

    let svc = Arc::clone(&service);
    table.register_typed(
        "save_settings_changes",
        move |params: SaveSettingsChangesParams, _| {
            svc.save_settings_changes(&params.changes, params.complete)
                .map_err(CommandError::failed)
        },
    )?;

    let svc = Arc::clone(&service);
    table.register_typed("settings.readKey", move |params: ReadSettingKeyParams, _| {
        svc.read_mirror_key(&params.key)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("settings.writeKey", move |params: WriteSettingKeyParams, _| {
        svc.write_mirror_key(&params.key, params.before, params.after)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("settings.background", move |_: EmptyParams, _| {
        Ok(svc.background_settings())
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("get_builtin_plugins", move |_: EmptyParams, _| {
        Ok(svc.get_builtin_plugins())
    })?;

    let svc = Arc::clone(&service);
    table.register_typed(
        "set_builtin_plugin_enabled",
        move |params: SetBuiltinEnabledParams, _| {
            svc.set_builtin_plugin_enabled(&params.id, params.enabled)
                .map_err(CommandError::from)
        },
    )?;

    let svc = Arc::clone(&service);
    table.register_typed(
        "set_builtin_plugin_config",
        move |params: SetBuiltinConfigParams, _| {
            svc.set_builtin_plugin_config(&params.id, &params.key, params.value)
                .map_err(CommandError::from)
        },
    )?;

    let svc = Arc::clone(&service);
    table.register_typed(
        "push_island_reminder",
        move |params: PushIslandReminderParams, _| {
            svc.push_island_reminder(params.reminder);
            Ok(())
        },
    )?;

    let svc = Arc::clone(&service);
    table.register_typed("set_notice_pause", move |params: SetNoticePauseParams, _| {
        svc.set_notice_pause(params.pause).map_err(CommandError::failed)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed(
        "get_island_reminders",
        move |params: GetIslandRemindersParams, _| {
            let world = World {
                island_open: params.island_open.unwrap_or(true),
                covered: params.covered,
                quiet: params.quiet,
            };
            Ok(svc.get_island_reminders(world))
        },
    )?;

    let svc = Arc::clone(&service);
    table.register_typed(
        "act_on_island_reminder",
        move |params: ActOnIslandReminderParams, _| {
            Ok(svc.act_on_island_reminder(&params.id, params.action, todos.as_deref()))
        },
    )?;

    Ok(())
}

use std::{path::PathBuf, sync::Arc};

use fuyu_base::user_error::UserError;
use serde_json::Value;

use crate::{
    builtins::BuiltinRegistry,
    commands::{CommandContext, CommandError, CommandTable},
    device_events::register as register_device_events_commands,
    events::EventSink,
    home_dir::commands::register as register_home_dir_commands,
    foundation::{register_commands as register_foundation_commands, FoundationService},
    outlet::OutletRunner,
    plugin_kernel::commands::register as register_plugin_kernel_commands,
    reminders::ReminderSink,
    settings::{Settings, SettingsHub, SettingsReader},
    settings_file::SyncedChange,
    lyrics::commands::register as register_lyrics_commands,
    recording::commands::register as register_recording_commands,
    media_control::commands::register as register_media_control_commands,
    reset_feed::commands::register as register_reset_feed_commands,
    system::commands::register as register_system_commands,
    translation::commands::register as register_translation_commands,
    voice_input::commands::register as register_voice_input_commands,
    todos::{
        commands::register as register_todo_commands,
        service::{TodoConfig, TodoService},
        worker as todo_worker,
    },
};

pub trait KernelHooks: Send + Sync {
    fn is_feature_enabled(&self, _feature_id: &str) -> bool {
        true
    }

    fn notify_sync_change(&self) {}

    fn notify_synced_settings(&self, _changes: &[SyncedChange]) {}

    fn play_completion_sound(&self) {}

    fn keep_awake_changed(&self) {}

    fn shortcut_problem(&self) -> Option<&'static str> {
        None
    }

    fn apply_proxy(&self, client: reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, UserError> {
        Ok(client)
    }

    fn translation_secret(&self, _provider_id: &str) -> Result<Option<String>, UserError> {
        Ok(None)
    }

    fn has_translation_secret(&self, _provider_id: &str) -> Result<bool, UserError> {
        Ok(false)
    }

    fn translation_key_origins(&self) -> Result<Vec<String>, UserError> {
        Ok(Vec::new())
    }

    fn approve_translation_key_origin(&self, _origin: &str) -> Result<(), UserError> {
        Ok(())
    }

    fn calendar_snapshot_updated(&self, _snapshot: &crate::calendar::snapshot::CalendarSnapshot, _sources: &[crate::calendar::sources::CalendarSource]) {}

    fn read_calendar_secret(&self, _id: &str) -> Result<Option<String>, UserError> {
        Ok(None)
    }

    fn save_calendar_secret(&self, _id: &str, _secret: &str) -> Result<(), UserError> {
        Ok(())
    }

    fn delete_calendar_secret(&self, _id: &str) -> Result<(), UserError> {
        Ok(())
    }

    fn read_usage_secret(&self, _kind: crate::claude_usage::UsageSecret, _account: &str) -> Result<Option<String>, UserError> {
        Ok(None)
    }

    fn save_usage_secret(&self, _kind: crate::claude_usage::UsageSecret, _account: &str, _secret: &str) -> Result<(), UserError> {
        Ok(())
    }

    fn delete_usage_secret(&self, _kind: crate::claude_usage::UsageSecret, _account: &str) -> Result<(), UserError> {
        Ok(())
    }

    fn find_command(&self, _name: &str) -> Option<PathBuf> {
        None
    }

    fn read_mail_secret(&self, _email: &str) -> Result<Option<String>, UserError> {
        Ok(None)
    }

    fn save_mail_secret(&self, _email: &str, _secret: &str) -> Result<(), UserError> {
        Ok(())
    }

    fn delete_mail_secret(&self, _email: &str) -> Result<(), UserError> {
        Ok(())
    }

    fn read_apple_music_token(&self) -> Result<Option<String>, UserError> {
        Ok(None)
    }

    fn translation_address(&self) -> Result<Option<String>, UserError> {
        Ok(None)
    }
}

#[derive(Debug, Default)]
pub struct DefaultHooks;

impl KernelHooks for DefaultHooks {}

#[derive(Clone)]
pub struct KernelEnv {
    pub events: Arc<dyn EventSink>,
    pub settings: Arc<dyn SettingsReader>,
    pub reminders: Arc<dyn ReminderSink>,
    pub hooks: Arc<dyn KernelHooks>,
    pub builtins: Arc<BuiltinRegistry>,
    pub settings_hub: Option<Arc<SettingsHub>>,
    pub outlet: Option<Arc<OutletRunner>>,
}

impl KernelEnv {
    pub fn new(
        events: Arc<dyn EventSink>,
        settings: Arc<dyn SettingsReader>,
        reminders: Arc<dyn ReminderSink>,
        hooks: Arc<dyn KernelHooks>,
    ) -> Self {
        Self {
            events,
            settings,
            reminders,
            hooks,
            builtins: Arc::new(BuiltinRegistry::new()),
            settings_hub: None,
            outlet: None,
        }
    }

    pub fn headless(
        events: Arc<dyn EventSink>,
        settings: Arc<dyn SettingsReader>,
        reminders: Arc<dyn ReminderSink>,
    ) -> Self {
        Self::new(events, settings, reminders, Arc::new(DefaultHooks))
    }

    pub fn headless_with_foundation(events: Arc<dyn EventSink>) -> Self {
        let hub = Arc::new(SettingsHub::new(Arc::clone(&events), Settings::default()));
        let outlet = Arc::new(OutletRunner::new());
        let builtins = Arc::new(BuiltinRegistry::new());
        Self {
            events,
            settings: Arc::clone(&hub) as Arc<dyn SettingsReader>,
            reminders: Arc::clone(&outlet) as Arc<dyn ReminderSink>,
            hooks: Arc::new(DefaultHooks),
            builtins,
            settings_hub: Some(hub),
            outlet: Some(outlet),
        }
    }

    pub fn with_builtins(mut self, builtins: Arc<BuiltinRegistry>) -> Self {
        self.builtins = builtins;
        self
    }

    pub fn with_settings_hub(mut self, hub: Arc<SettingsHub>) -> Self {
        self.settings_hub = Some(hub);
        self
    }

    pub fn with_outlet(mut self, outlet: Arc<OutletRunner>) -> Self {
        self.outlet = Some(outlet);
        self
    }
}

pub struct Kernel {
    env: KernelEnv,
    foundation: Arc<FoundationService>,
    todos: Arc<TodoService>,
    commands: CommandTable,
}

impl Kernel {
    pub fn new(config: TodoConfig, env: KernelEnv) -> Result<Self, String> {
        let home = config.dir.clone();
        let foundation = Arc::new(FoundationService::new(home.clone(), env.clone()));
        let todos = Arc::new(TodoService::new(config, env.clone()));
        let mut commands = CommandTable::new();
        register_foundation_commands(&mut commands, Arc::clone(&foundation), Some(Arc::clone(&todos)))?;
        register_device_events_commands(&mut commands)?;
        register_todo_commands(&mut commands, Arc::clone(&todos))?;
        register_translation_commands(&mut commands, Arc::clone(&env.hooks))?;
        register_lyrics_commands(&mut commands, home.clone(), Arc::clone(&env.hooks))?;
        register_recording_commands(&mut commands)?;
        register_media_control_commands(&mut commands, home.clone(), Arc::clone(&env.builtins))?;
        register_reset_feed_commands(&mut commands, home.clone(), Arc::clone(&env.builtins), Arc::clone(&env.hooks))?;
        register_system_commands(&mut commands, home.clone())?;
        register_home_dir_commands(&mut commands, home.clone())?;
        register_voice_input_commands(&mut commands, home.clone(), Arc::clone(&env.events))?;
        register_plugin_kernel_commands(&mut commands, home, env.clone())?;
        Ok(Self {
            env,
            foundation,
            todos,
            commands,
        })
    }

    pub fn headless(dir: PathBuf, env: KernelEnv) -> Result<Self, String> {
        let config = TodoConfig {
            dir,
            legacy_save_dir: None,
            default_save_dir: None,
            app_version: "0.0.0".to_owned(),
        };
        Self::new(config, env)
    }

    pub fn env(&self) -> &KernelEnv {
        &self.env
    }

    pub fn foundation(&self) -> &Arc<FoundationService> {
        &self.foundation
    }

    pub fn todos(&self) -> &Arc<TodoService> {
        &self.todos
    }

    pub fn commands(&self) -> &CommandTable {
        &self.commands
    }

    pub fn call(&self, name: &str, params: Value) -> Result<Value, CommandError> {
        self.commands.call(name, params)
    }

    pub fn call_with(&self, name: &str, params: Value, ctx: &CommandContext) -> Result<Value, CommandError> {
        self.commands.call_with(name, params, ctx)
    }

    pub fn start_workers(&self) {
        todo_worker::start(Arc::clone(&self.todos));
    }

    pub fn stop_workers(&self) {
        todo_worker::stop(&self.todos);
    }
}

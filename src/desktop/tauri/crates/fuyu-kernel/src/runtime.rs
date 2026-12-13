use std::{path::PathBuf, sync::Arc};

use serde_json::Value;

use crate::{
    commands::{CommandContext, CommandError, CommandTable},
    events::EventSink,
    reminders::ReminderSink,
    settings::SettingsReader,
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

    fn play_completion_sound(&self) {}

    fn shortcut_problem(&self) -> Option<&'static str> {
        None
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
        }
    }

    pub fn headless(
        events: Arc<dyn EventSink>,
        settings: Arc<dyn SettingsReader>,
        reminders: Arc<dyn ReminderSink>,
    ) -> Self {
        Self::new(events, settings, reminders, Arc::new(DefaultHooks))
    }
}

pub struct Kernel {
    env: KernelEnv,
    todos: Arc<TodoService>,
    commands: CommandTable,
}

impl Kernel {
    pub fn new(config: TodoConfig, env: KernelEnv) -> Result<Self, String> {
        let todos = Arc::new(TodoService::new(config, env.clone()));
        let mut commands = CommandTable::new();
        register_todo_commands(&mut commands, Arc::clone(&todos))?;
        Ok(Self { env, todos, commands })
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
}

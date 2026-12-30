//! `commands/v1`: the commands of every plugin that is on, and how to run one.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "commands/v1";

/// 主程序核对过的动作位置。三个字段都相同才是同一个位置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ActionSlot {
    /// 声明这个位置的插件 ID。执行命令时用 Command.plugin。
    pub owner: String,
    /// 所有者给位置起的本地名。
    pub name: String,
    /// 位置的版本，与插件版本无关。
    pub version: u32,
}

impl ActionSlot {
    pub const fn new(owner: String, name: String, version: u32) -> Self {
        Self { owner, name, version }
    }
}

/// One command of a plugin that is on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Command {
    /// The plugin that has it.
    pub plugin: String,
    /// Its id, unique within the plugin.
    pub id: String,
    /// Its name in the user's language.
    pub title: String,
    /// The plugin's name in the user's language.
    pub plugin_title: String,
    /// Other words to find it by: both names in the other language and the plugin's keywords.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub words: Vec<String>,
    /// The shortcut that runs it now.
    pub key: Option<String>,
    /// Running it opens the island.
    pub opens_island: bool,
    /// It works on the selected text, so it does little when run from a list.
    pub takes_selection: bool,
    /// It works on a link or file handed in from outside, so it does little when run from a list.
    pub takes_handed: bool,
    /// 当前匹配的位置，按所有者、位置名、版本排序。老主程序省略。收到 changed 后重新列出。
    #[serde(skip_serializing_if = "Vec::is_empty", deserialize_with = "fuyu_api::read_items")]
    pub action_slots: Vec<ActionSlot>,
}

impl Command {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Command {
    with_plugin => plugin: String,
    with_id => id: String,
    with_title => title: String,
    with_plugin_title => plugin_title: String,
    with_words => words: Vec<String>,
    with_key => key: Option<String>,
    with_opens_island => opens_island: bool,
    with_takes_selection => takes_selection: bool,
    with_takes_handed => takes_handed: bool,
    with_action_slots => action_slots: Vec<ActionSlot>,
});

/// One installed plugin.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Plugin {
    /// Its id.
    pub id: String,
    /// Its name in the user's language.
    pub title: String,
    /// Whether it is on; a plugin that sleeps until it is needed is on.
    pub on: bool,
    /// The plugin it says it is part of; empty when it stands on its own.
    pub part_of: String,
    /// It is on but does not run, because the program it works with is not on this computer.
    pub absent: bool,
}

impl Plugin {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Plugin { with_id => id: String, with_title => title: String, with_on => on: bool, with_part_of => part_of: String, with_absent => absent: bool });

/// Which command to run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Run {
    /// The plugin that has it.
    pub plugin: String,
    /// Its id.
    pub id: String,
}

impl Run {
    pub const fn new(plugin: String, id: String) -> Self {
        Self { plugin, id }
    }
}

service! {
    /// Commands of the plugins that are on.
    pub trait Commands as CommandsV1 = "commands/v1" {
        /// Every command, the plugin installed first at the front.
        async fn list(()) -> Vec<Command>, items;
        /// 搜索没有结果时可列出的命令，顺序和 list 一样。
        async fn fallback(()) -> Vec<Command>, items;
        /// Every installed plugin.
        async fn plugins(()) -> Vec<Plugin>, items;
        /// Run a command, as if its shortcut was pressed. Fails with `not-found` when there is no
        /// such command or its plugin is off.
        async fn run(Run) -> ();
        /// A plugin was installed, removed, turned on or off, or a shortcut changed.
        event changed -> ();
    }
}

#[derive(Default)]
struct Held {
    commands: Vec<Command>,
    plugins: Vec<Plugin>,
    ran: Vec<Run>,
    fallback: Vec<Run>,
}

/// Commands for plugin tests: it lists what the test put in and remembers what was run.
#[derive(Default)]
pub struct FakeCommands(Mutex<Held>);

impl FakeCommands {
    /// What `list` answers from here on.
    pub fn set_commands(&self, commands: Vec<Command>) {
        self.lock().commands = commands;
    }

    /// 指定哪些命令在搜索没有结果时列出。
    pub fn set_fallback(&self, commands: Vec<Run>) {
        self.lock().fallback = commands;
    }

    /// What `plugins` answers from here on.
    pub fn set_plugins(&self, plugins: Vec<Plugin>) {
        self.lock().plugins = plugins;
    }

    /// What was run so far, in order.
    pub fn ran(&self) -> Vec<Run> {
        self.lock().ran.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn start(&self, run: Run) -> Result<(), Failure> {
        let mut held = self.lock();
        let known = held.commands.iter().any(|one| one.plugin == run.plugin && one.id == run.id);
        if !known {
            return Err(Failure::new("not-found", format!("{} has no command {}", run.plugin, run.id)));
        }
        held.ran.push(run);
        Ok(())
    }
}

impl Commands for FakeCommands {
    fn list(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Command>, Failure>> {
        let commands = self.lock().commands.clone();
        Box::pin(std::future::ready(Ok(commands)))
    }

    fn fallback(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Vec<Command>, Failure>> {
        let held = self.lock();
        let commands = held.commands.iter().filter(|c| {
            held.fallback.iter().any(|key| key.plugin == c.plugin && key.id == c.id)
        }).cloned().collect();
        Box::pin(std::future::ready(Ok(commands)))
    }

    fn plugins(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Plugin>, Failure>> {
        let plugins = self.lock().plugins.clone();
        Box::pin(std::future::ready(Ok(plugins)))
    }

    fn run(&self, _caller: Caller, request: Run) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(std::future::ready(self.start(request)))
    }
}

#[cfg(test)]
mod tests {
    use fuyu_api::{Json, decode, decode_items, encode};

    use super::*;

    #[test]
    fn action_slots_are_optional_and_bad_items_do_not_drop_the_command() {
        let old: Command = decode(br#"{"plugin":"@a/b","id":"go"}"#).unwrap();
        assert!(old.action_slots.is_empty());
        let wire: Json = decode(&encode(&old).unwrap()).unwrap();
        assert!(wire.get("actionSlots").is_none());

        let commands = decode_items::<Command>(br#"[
          {"plugin":"@a/b","id":"go","actionSlots":[
            {"owner":"@a/host","name":"bar"},
            {"owner":"@a/host","name":"bar","version":1,"future":true}
          ]}
        ]"#).unwrap();
        let slot = ActionSlot::new("@a/host".into(), "bar".into(), 1);
        assert_eq!(commands, [old.with_action_slots(vec![slot])]);
        #[derive(Deserialize)]
        struct OldCommand {
            plugin: String,
            id: String,
        }
        let legacy: OldCommand = decode(&encode(&commands[0]).unwrap()).unwrap();
        assert_eq!((legacy.plugin.as_str(), legacy.id.as_str()), ("@a/b", "go"));
        assert!(decode::<Run>(br#"{"id":"go"}"#).is_err());
    }
}

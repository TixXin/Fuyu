//! The hooks of an agent whose JSON file takes the command lines `relay/v1` writes, as they are.

use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::Fs;
use fuyu_system_relay::{HookLine, Relay};
use serde_json::{Map, Value, json};

use super::Plan;
use crate::files::Found;

/// One hook to write.
#[derive(Debug, Clone, Copy)]
pub struct Hook {
    pub event: &'static str,
    /// Which tools or notices it fires for; empty leaves the key out.
    pub matcher: &'static str,
    /// The relay channel its command uses.
    pub channel: &'static str,
    pub seconds: u32,
}

/// How one agent's file is laid out and what goes into it.
#[derive(Debug, Clone, Copy)]
pub struct Shape {
    /// The agent's name in the hook commands.
    pub agent: &'static str,
    pub channels: &'static [&'static str],
    pub hooks: &'static [Hook],
    /// The events are under a `hooks` key; otherwise the whole file is the events.
    pub nested: bool,
    /// An entry is a hook itself, not a group with a `hooks` list.
    pub flat: bool,
    /// The key an entry names its time limit with.
    pub limit: &'static str,
    /// The file has to say `"version": 1`.
    pub versioned: bool,
}

impl Shape {
    fn bare(&self, program: &str) -> Plan {
        Plan {
            nested: self.nested,
            flat: self.flat,
            program: program.to_owned(),
            agent: self.agent,
            channels: self.channels,
            ..Plan::default()
        }
    }

    fn entry(&self, hook: &Hook, command: &str) -> Value {
        let mut one = Map::new();
        one.insert("type".to_owned(), json!("command"));
        one.insert("command".to_owned(), json!(command));
        one.insert(self.limit.to_owned(), json!(hook.seconds));
        let mut entry = Map::new();
        if !hook.matcher.is_empty() {
            entry.insert("matcher".to_owned(), json!(hook.matcher));
        }
        if self.flat {
            entry.extend(one);
        } else {
            entry.insert("hooks".to_owned(), json!([one]));
        }
        Value::Object(entry)
    }

    async fn plan(&self, relay: &dyn Relay, program: &str) -> Result<Plan, String> {
        let mut lines = Vec::with_capacity(self.channels.len());
        for channel in self.channels {
            let line = HookLine { args: vec![(*channel).to_owned(), self.agent.to_owned()] };
            let hook = relay.hook_line(Caller::default(), line).await.map_err(|failure| failure.to_string())?;
            lines.push((*channel, hook.command));
        }
        let wanted = self.hooks.iter().filter_map(|hook| {
            let (_, command) = lines.iter().find(|(channel, _)| *channel == hook.channel)?;
            Some((hook.event, self.entry(hook, command)))
        });
        let mut plan = self.bare(program);
        plan.wanted = wanted.collect();
        plan.commands = lines.into_iter().map(|(_, command)| command).collect();
        if self.versioned {
            plan.defaults = vec![("version", json!(1))];
        }
        Ok(plan)
    }

    /// What the file says about the hooks now.
    pub async fn check(self, fs: Arc<dyn Fs>, relay: Arc<dyn Relay>, path: String, program: String) -> Found {
        super::check(&*fs, &path, self.plan(&*relay, &program)).await
    }

    /// Writes the hooks, taking out what an old Fuyu left. Returns the old entries.
    pub async fn install(
        self,
        fs: Arc<dyn Fs>,
        relay: Arc<dyn Relay>,
        path: String,
        program: String,
    ) -> Result<Vec<String>, String> {
        let plan = self.plan(&*relay, &program).await?;
        super::install(&*fs, &path, &plan).await
    }

    /// Takes the hooks out again, giving back the old ones.
    pub async fn uninstall(self, fs: Arc<dyn Fs>, path: String, program: String) -> Result<(), String> {
        super::uninstall(&*fs, &path, &self.bare(&program)).await
    }

    /// [`Shape::check`] when an old Fuyu keeps its hooks in a file of its own, `old`, beside the one
    /// written here.
    pub async fn check_beside(
        self,
        fs: Arc<dyn Fs>,
        relay: Arc<dyn Relay>,
        path: String,
        old: &'static str,
        program: String,
    ) -> Found {
        let theirs = sibling(&path, old);
        if self.check(fs.clone(), relay.clone(), theirs, program.clone()).await == Found::Old {
            return Found::Old;
        }
        self.check(fs, relay, path, program).await
    }

    /// Writes the hooks into the new file and takes the old entries out of the old one.
    pub async fn install_beside(
        self,
        fs: Arc<dyn Fs>,
        relay: Arc<dyn Relay>,
        path: String,
        old: &'static str,
        program: String,
    ) -> Result<Vec<String>, String> {
        let theirs = sibling(&path, old);
        let mut taken = self.install(fs.clone(), relay.clone(), path, program.clone()).await?;
        if self.check(fs.clone(), relay.clone(), theirs.clone(), program.clone()).await == Found::Old {
            let only_out = Self { hooks: &[], ..self };
            taken.extend(only_out.install(fs, relay, theirs, program).await?);
        }
        Ok(taken)
    }

    /// Takes the hooks out of the new file and gives the old one its entries back.
    pub async fn uninstall_beside(self, fs: Arc<dyn Fs>, path: String, old: &'static str, program: String) -> Result<(), String> {
        let theirs = sibling(&path, old);
        let done = self.uninstall(fs.clone(), path, program.clone()).await;
        let back = self.uninstall(fs, theirs, program).await;
        done.and(back)
    }
}

fn sibling(path: &str, name: &str) -> String {
    path.rsplit_once('/').map_or_else(|| name.to_owned(), |(folder, _)| format!("{folder}/{name}"))
}

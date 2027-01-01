mod desktop;
mod files;
mod known;
mod setup;

use std::{future::Future, sync::Arc};

use fuyu_libs_agents::{Desk, Desktop, Found, Harness, Known, config_file};
use fuyu_plugin::{Movable, Texts};
use fuyu_system_data::fs::Fs;

pub use crate::setup::HOOKS;

fn listed_first(value: &str) -> &str {
    let first = value
        .split(',')
        .map(str::trim)
        .find(|part| !part.is_empty())
        .unwrap_or_default();
    let whole = first.starts_with(['/', '\\'])
        || first.get(1..3).is_some_and(|after| after == ":/" || after == ":\\");
    if whole { first } else { "" }
}

#[derive(Default)]
pub struct ClaudeCode;

impl Harness for ClaudeCode {
    const AGENT: &'static str = "claudeCode";
    const CHANNELS: &'static [&'static str] = &["approval", "ask", "status"];
    const CONFIG_ENV: &'static str = "CLAUDE_CONFIG_DIR";
    const OLD_FOLDER: Option<&'static str> = Some("claudeCode");
    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };
    const LINKS: bool = true;
    const SUBAGENTS: bool = true;
    const KNOWS: bool = true;

    fn name(_agent: &str) -> &'static str {
        "Claude Code"
    }

    fn link(fs: Arc<dyn Fs>, session: String, since_ms: u64) -> impl Future<Output = String> + Movable + 'static {
        desktop::link(fs, session, since_ms)
    }

    fn desktop(fs: Arc<dyn Fs>, session: String, since_ms: u64) -> impl Future<Output = Desktop> + Movable + 'static {
        desktop::lookup(fs, session, since_ms)
    }

    fn known(fs: Arc<dyn Fs>, record: String) -> impl Future<Output = Known> + Movable + 'static {
        known::read(fs, record)
    }

    fn path(configured: &str, from_env: &str, home: &str) -> String {
        config_file(configured, listed_first(from_env), home, ".claude", "settings.json")
    }

    fn check(context: fuyu_libs_agents::HookContext) -> impl Future<Output = Found> + Movable + 'static {
        let fuyu_libs_agents::HookContext { fs, relay, path, program, .. } = context;
        files::check(fs, relay, path, program)
    }

    fn install(context: fuyu_libs_agents::HookContext) -> impl Future<Output = Result<Vec<String>, String>> + Movable + 'static {
        let fuyu_libs_agents::HookContext { fs, relay, path, program, .. } = context;
        files::install(fs, relay, path, program)
    }

    fn uninstall(context: fuyu_libs_agents::Uninstall) -> impl Future<Output = Result<(), String>> + Movable + 'static {
        let fuyu_libs_agents::Uninstall { fs, path, program, .. } = context;
        files::uninstall(fs, path, program)
    }
}

pub type Claude = Desk<ClaudeCode>;

fuyu_plugin::export!(Claude);

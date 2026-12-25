mod desktop;
mod files;
mod json;
mod setup;

use std::{future::Future, sync::Arc};

use fuyu_libs_agents::{Desk, Found, Harness, config_file};
use fuyu_plugin::{Movable, Texts};
use fuyu_system_data::fs::Fs;
use fuyu_system_relay::Relay;

pub use crate::setup::HOOKS;

#[derive(Default)]
pub struct ClaudeCode;

impl Harness for ClaudeCode {
    const AGENT: &'static str = "claudeCode";
    const CHANNELS: &'static [&'static str] = &["approval", "ask", "status"];
    const CONFIG_ENV: &'static str = "CLAUDE_CONFIG_DIR";
    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };
    const LINKS: bool = true;

    fn link(fs: Arc<dyn Fs>, session: String, since_ms: u64) -> impl Future<Output = String> + Movable + 'static {
        desktop::link(fs, session, since_ms)
    }

    fn path(configured: &str, from_env: &str, home: &str) -> String {
        config_file(configured, from_env, home, ".claude", "settings.json")
    }

    fn check(
        fs: Arc<dyn Fs>,
        relay: Arc<dyn Relay>,
        path: String,
        program: String,
    ) -> impl Future<Output = Found> + Movable + 'static {
        files::check(fs, relay, path, program)
    }

    fn install(
        fs: Arc<dyn Fs>,
        relay: Arc<dyn Relay>,
        path: String,
        program: String,
    ) -> impl Future<Output = Result<Vec<String>, String>> + Movable + 'static {
        files::install(fs, relay, path, program)
    }

    fn uninstall(
        fs: Arc<dyn Fs>,
        path: String,
        program: String,
        _kept: Vec<String>,
    ) -> impl Future<Output = Result<(), String>> + Movable + 'static {
        files::uninstall(fs, path, program)
    }
}

pub type Claude = Desk<ClaudeCode>;

fuyu_plugin::export!(Claude);

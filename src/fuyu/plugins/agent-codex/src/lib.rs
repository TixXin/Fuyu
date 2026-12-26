mod config;
mod files;

use std::{future::Future, sync::Arc};

use fuyu_libs_agents::{Desk, Found, Harness, config_file};
use fuyu_plugin::{Movable, Texts};
use fuyu_system_data::fs::Fs;
use fuyu_system_relay::Relay;

pub use crate::config::HOOKS;

#[derive(Default)]
pub struct CodexCli;

impl Harness for CodexCli {
    const AGENT: &'static str = "codex";
    const CHANNELS: &'static [&'static str] = &["approval", "status"];
    const CONFIG_ENV: &'static str = "CODEX_HOME";
    const OLD_FOLDER: Option<&'static str> = Some("codex");
    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };
    const TRUST_NOTE: bool = true;
    const LATE_RESULTS: bool = true;
    const SHOWS_REASON: bool = true;
    const REWRITES_CONFIG: bool = true;

    fn path(configured: &str, from_env: &str, home: &str) -> String {
        config_file(configured, from_env, home, ".codex", "config.toml")
    }

    fn check(
        fs: Arc<dyn Fs>,
        relay: Arc<dyn Relay>,
        path: String,
        _program: String,
    ) -> impl Future<Output = Found> + Movable + 'static {
        files::check(fs, relay, path)
    }

    fn install(
        fs: Arc<dyn Fs>,
        relay: Arc<dyn Relay>,
        path: String,
        _program: String,
    ) -> impl Future<Output = Result<Vec<String>, String>> + Movable + 'static {
        files::install(fs, relay, path)
    }

    fn uninstall(
        fs: Arc<dyn Fs>,
        path: String,
        _program: String,
        kept: Vec<String>,
    ) -> impl Future<Output = Result<(), String>> + Movable + 'static {
        files::uninstall(fs, path, kept)
    }
}

pub type Codex = Desk<CodexCli>;

fuyu_plugin::export!(Codex);

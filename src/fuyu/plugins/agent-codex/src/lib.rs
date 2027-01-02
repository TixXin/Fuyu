mod config;
mod files;
mod known;

use std::{future::Future, sync::Arc};

use fuyu_libs_agents::{Desk, Found, Harness, Known, config_file};
use fuyu_plugin::{Movable, Texts};
use fuyu_system_data::fs::Fs;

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
    const KNOWS: bool = true;

    fn name(_agent: &str) -> &'static str {
        "Codex"
    }

    fn path(configured: &str, from_env: &str, home: &str) -> String {
        config_file(configured, from_env, home, ".codex", "config.toml")
    }

    fn known(fs: Arc<dyn Fs>, record: String) -> impl Future<Output = Known> + Movable + 'static {
        known::read(fs, record)
    }

    fn check(context: fuyu_libs_agents::HookContext) -> impl Future<Output = Found> + Movable + 'static {
        let fuyu_libs_agents::HookContext { fs, relay, path, .. } = context;
        files::check(fs, relay, path)
    }

    fn install(context: fuyu_libs_agents::HookContext) -> impl Future<Output = Result<Vec<String>, String>> + Movable + 'static {
        let fuyu_libs_agents::HookContext { fs, relay, path, .. } = context;
        files::install(fs, relay, path)
    }

    fn uninstall(context: fuyu_libs_agents::Uninstall) -> impl Future<Output = Result<(), String>> + Movable + 'static {
        let fuyu_libs_agents::Uninstall { fs, path, kept, .. } = context;
        files::uninstall(fs, path, kept)
    }
}

pub type Codex = Desk<CodexCli>;

fuyu_plugin::export!(Codex);

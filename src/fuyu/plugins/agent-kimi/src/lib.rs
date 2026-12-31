mod config;
mod files;
mod records;

use std::{future::Future, sync::Arc};

use fuyu_libs_agents::{Body, Chat, Desk, Found, Harness, Recorded, config_file};
use fuyu_plugin::{Movable, Texts};
use fuyu_system_data::fs::Fs;

pub use crate::config::HOOKS;

#[derive(Default)]
pub struct KimiCode;

impl Harness for KimiCode {
    const AGENT: &'static str = "kimiCode";
    const CHANNELS: &'static [&'static str] = &["status"];
    const CONFIG_ENV: &'static str = "KIMI_CODE_HOME";
    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };
    const TRUST_NOTE: bool = true;
    const APPROVES: bool = false;
    const RECORDS: &'static str = "sessions";

    fn name(_agent: &str) -> &'static str {
        "Kimi Code"
    }

    fn body(text: &str) -> Option<Body> {
        records::body(text)
    }

    fn path(configured: &str, from_env: &str, home: &str) -> String {
        config_file(configured, from_env, home, ".kimi-code", "config.toml")
    }

    fn folder(configured: &str, from_env: &str, home: &str) -> String {
        let path = Self::path(configured, from_env, home);
        path.strip_suffix("/config.toml").unwrap_or(&path).to_owned()
    }

    fn chats(fs: Arc<dyn Fs>, folder: String) -> impl Future<Output = Vec<Chat>> + Movable + 'static {
        records::chats(fs, folder)
    }

    fn record(fs: Arc<dyn Fs>, chat: Chat) -> impl Future<Output = Option<Recorded>> + Movable + 'static {
        records::read(fs, chat)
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
        let fuyu_libs_agents::Uninstall { fs, path, kept, .. } = context;
        files::uninstall(fs, path, kept)
    }
}

pub type Kimi = Desk<KimiCode>;

fuyu_plugin::export!(Kimi);

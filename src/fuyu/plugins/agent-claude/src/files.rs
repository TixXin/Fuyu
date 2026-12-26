use std::sync::Arc;

use fuyu_libs_agents::{Found, hookfile};
use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::Fs;
use fuyu_system_relay::{HookLine, Relay};

use crate::setup::{self, Commands};

pub async fn check(fs: Arc<dyn Fs>, relay: Arc<dyn Relay>, path: String, program: String) -> Found {
    let plan = async { commands(&*relay).await.map(|commands| setup::plan(&program, &commands)) };
    hookfile::check(&*fs, &path, plan).await
}

async fn commands(relay: &dyn Relay) -> Result<Commands, String> {
    let line = async |channel: &str| {
        let line = HookLine { args: vec![channel.to_owned(), "claudeCode".to_owned()] };
        relay.hook_line(Caller::default(), line).await.map_err(|failure| failure.to_string())
    };
    let status = line("status").await?;
    Ok(Commands {
        bash: status.bash,
        status: status.command,
        approval: line("approval").await?.command,
        ask: line("ask").await?.command,
    })
}

pub async fn install(fs: Arc<dyn Fs>, relay: Arc<dyn Relay>, path: String, program: String) -> Result<Vec<String>, String> {
    let commands = commands(&*relay).await?;
    hookfile::install(&*fs, &path, &setup::plan(&program, &commands)).await
}

pub async fn uninstall(fs: Arc<dyn Fs>, path: String, program: String) -> Result<(), String> {
    hookfile::uninstall(&*fs, &path, &setup::plan(&program, &Commands::default())).await
}

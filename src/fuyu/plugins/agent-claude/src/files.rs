use std::sync::Arc;

use fuyu_libs_agents::{CHANGED, Found, RETRIES, edit, read, set_aside, undo};
use fuyu_libs_edits::json;
use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::{Fs, Step};
use fuyu_system_relay::{HookLine, Relay};
use serde_json::Value;

use crate::setup::{self, Commands};

pub async fn check(fs: Arc<dyn Fs>, relay: Arc<dyn Relay>, path: String, program: String) -> Found {
    let content = match read(&*fs, &path).await {
        Ok(Some(content)) => content,
        Ok(None) => return Found::Missing,
        Err(_) => return Found::Broken,
    };
    match commands(&*relay).await {
        Ok(commands) => setup::inspect(&content, &program, &commands),
        Err(_) => Found::Broken,
    }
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

fn cut(words: &str) -> Step {
    Step::CutItems { under: vec!["hooks".to_owned()], words: words.to_owned() }
}

pub async fn install(fs: Arc<dyn Fs>, relay: Arc<dyn Relay>, path: String, program: String) -> Result<Vec<String>, String> {
    let commands = commands(&*relay).await?;
    let mut tries = 0;
    loop {
        match install_once(&*fs, &commands, &path, &program).await {
            Err(reason) if reason == CHANGED && tries < RETRIES => tries += 1,
            done => return done,
        }
    }
}

async fn install_once(fs: &dyn Fs, commands: &Commands, path: &str, program: &str) -> Result<Vec<String>, String> {
    let original = read(fs, path).await?.unwrap_or_default();
    let installed = setup::install(&original, program, commands)?;
    let mut back = vec![cut(&commands.status), cut(&commands.approval), cut(&commands.ask)];
    let taken: Vec<String> = installed.replaced.iter().map(|one| one.entry.clone()).collect();
    for one in installed.replaced {
        let item: Value = serde_json::from_str(&one.entry).map_err(|error| error.to_string())?;
        back.push(Step::PutItem { under: vec!["hooks".to_owned(), one.event], item });
    }
    if !taken.is_empty() {
        set_aside(fs, path, &original).await?;
    }
    edit(fs, path, original, installed.content, back).await?;
    Ok(taken)
}

pub async fn uninstall(fs: Arc<dyn Fs>, path: String, program: String) -> Result<(), String> {
    let mut tries = 0;
    loop {
        match uninstall_once(&*fs, &path, &program).await {
            Err(reason) if reason == CHANGED && tries < RETRIES => tries += 1,
            done => return done,
        }
    }
}

async fn uninstall_once(fs: &dyn Fs, path: &str, program: &str) -> Result<(), String> {
    undo(fs, path).await?;
    let Some(original) = read(fs, path).await? else { return Ok(()) };
    let mut content = original.clone();
    let left = setup::left(&content, program)?;
    if left.is_empty() {
        return Ok(());
    }
    for command in &left {
        content = json::cut(&content, &["hooks"], command).map_err(|error| error.to_string())?;
    }
    edit(fs, path, original, content, left.iter().map(|command| cut(command)).collect()).await?;
    undo(fs, path).await.map(drop)
}

use std::sync::Arc;

use fuyu_libs_agents::{CHANGED, Found, RETRIES, edit, read, set_aside, undo};
use fuyu_plugin::{api::Caller, sort_few};
use fuyu_system_data::fs::{Fs, Remove, Step};
use fuyu_system_relay::{HookLine, Relay};

use crate::config::{self, BEGIN, Commands, END};

async fn commands(relay: &dyn Relay) -> Result<Commands, String> {
    let line = async |channel: &str| {
        let line = HookLine { args: vec![channel.to_owned(), "codex".to_owned()] };
        relay.hook_line(Caller::default(), line).await.map(|hook| hook.command).map_err(|failure| failure.to_string())
    };
    Ok(Commands { status: line("status").await?, approval: line("approval").await? })
}

fn back(taken: &[String]) -> Vec<Step> {
    let mut steps = vec![Step::CutBlock { begin: BEGIN.to_owned(), end: END.to_owned() }];
    if !taken.is_empty() {
        steps.push(Step::PutText { text: taken.concat() });
    }
    steps
}

pub async fn check(fs: Arc<dyn Fs>, relay: Arc<dyn Relay>, path: String) -> Found {
    let content = match read(&*fs, &path).await {
        Ok(Some(content)) => content,
        Ok(None) => return Found::Missing,
        Err(_) => return Found::Broken,
    };
    let Ok(commands) = commands(&*relay).await else { return Found::Broken };
    let seen = config::inspect(&content, &commands);
    if seen.crowded
        && let Ok(tidied) = config::install(&content, &commands)
    {
        let _ = edit(&*fs, &path, content, tidied.content, back(&tidied.taken)).await;
    }
    seen.found
}

pub async fn install(fs: Arc<dyn Fs>, relay: Arc<dyn Relay>, path: String) -> Result<Vec<String>, String> {
    let commands = commands(&*relay).await?;
    let mut tries = 0;
    loop {
        match install_once(&*fs, &commands, &path).await {
            Err(reason) if reason == CHANGED && tries < RETRIES => tries += 1,
            done => return done,
        }
    }
}

async fn install_once(fs: &dyn Fs, commands: &Commands, path: &str) -> Result<Vec<String>, String> {
    let original = read(fs, path).await?.unwrap_or_default();
    let installed = config::install(&original, commands)?;
    if !installed.taken.is_empty() {
        set_aside(fs, path, &original).await?;
    }
    edit(fs, path, original, installed.content, back(&installed.taken)).await?;
    Ok(installed.taken)
}

fn lines(text: &str) -> Vec<String> {
    let squeezed = text.lines().map(|line| line.split_whitespace().collect::<String>());
    let mut lines: Vec<String> = squeezed.filter(|line| !line.is_empty()).collect();
    sort_few(&mut lines, String::cmp);
    lines
}

pub async fn uninstall(fs: Arc<dyn Fs>, path: String, kept: Vec<String>) -> Result<(), String> {
    let mut tries = 0;
    loop {
        match uninstall_once(&*fs, &path, &kept).await {
            Err(reason) if reason == CHANGED && tries < RETRIES => tries += 1,
            done => return done,
        }
    }
}

async fn uninstall_once(fs: &dyn Fs, path: &str, kept: &[String]) -> Result<(), String> {
    let before = read(fs, path).await?;
    let undone = undo(fs, path).await;
    let restored = matches!(undone, Ok(true));
    let undone = undone.map(drop);
    let Some(before) = before else { return undone };
    let now = read(fs, path).await?.unwrap_or_default();
    let give_back = if restored { config::old_parts(&now) } else { kept.to_vec() };
    let next = match config::remove(&before, &give_back) {
        Ok(next) => next,
        Err(_) => config::remove(&now, &give_back)?,
    };
    if lines(&next) == lines(&now) || restored && config::alike(&next, &now) {
        return undone;
    }
    let emptied = next.trim_start_matches('\u{feff}').trim().is_empty();
    edit(fs, path, now, next, back(&[])).await?;
    undo(fs, path).await?;
    if emptied && read(fs, path).await?.is_some_and(|left| left.trim_start_matches('\u{feff}').trim().is_empty()) {
        let gone = Remove { path: path.to_owned(), recursive: false, permanent: false };
        fs.remove(Caller::default(), gone).await.map_err(|failure| failure.to_string())?;
    }
    Ok(())
}

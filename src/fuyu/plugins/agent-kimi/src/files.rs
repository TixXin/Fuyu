use std::sync::Arc;

use fuyu_libs_agents::{CHANGED, Found, RETRIES, cmd_line, edit, read, set_aside, undo};
use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::{Fs, Step};
use fuyu_system_relay::{HookLine, Relay};

use crate::config::{self, BEGIN, END};

async fn command(relay: &dyn Relay, program: &str) -> Result<String, String> {
    if program.to_ascii_lowercase().ends_with(".exe") {
        return cmd_line(program, &["status", "kimiCode"]);
    }
    let line = HookLine { args: vec!["status".to_owned(), "kimiCode".to_owned()] };
    relay.hook_line(Caller::default(), line).await.map(|hook| hook.command).map_err(|failure| failure.to_string())
}

fn back(taken: &[String]) -> Vec<Step> {
    let mut steps = vec![Step::CutBlock { begin: BEGIN.to_owned(), end: END.to_owned() }];
    if !taken.is_empty() {
        steps.push(Step::PutText { text: taken.concat() });
    }
    steps
}

pub async fn check(fs: Arc<dyn Fs>, relay: Arc<dyn Relay>, path: String, program: String) -> Found {
    let content = match read(&*fs, &path).await {
        Ok(Some(content)) => content,
        Ok(None) => return Found::Missing,
        Err(_) => return Found::Broken,
    };
    match command(&*relay, &program).await {
        Ok(command) => config::inspect(&content, &command),
        Err(_) => Found::Broken,
    }
}

pub async fn install(fs: Arc<dyn Fs>, relay: Arc<dyn Relay>, path: String, program: String) -> Result<Vec<String>, String> {
    let command = command(&*relay, &program).await?;
    let mut tries = 0;
    loop {
        match install_once(&*fs, &command, &path).await {
            Err(reason) if reason == CHANGED && tries < RETRIES => tries += 1,
            done => return done,
        }
    }
}

async fn install_once(fs: &dyn Fs, command: &str, path: &str) -> Result<Vec<String>, String> {
    let original = read(fs, path).await?.unwrap_or_default();
    let installed = config::install(&original, command)?;
    if !installed.taken.is_empty() {
        set_aside(fs, path, &original).await?;
    }
    edit(fs, path, original, installed.content, back(&installed.taken)).await?;
    Ok(installed.taken)
}

fn lines(text: &str) -> Vec<String> {
    let squeezed = text.lines().map(|line| line.split_whitespace().collect::<String>());
    let mut lines: Vec<String> = squeezed.filter(|line| !line.is_empty()).collect();
    lines.sort_unstable();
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
    edit(fs, path, now, next, back(&[])).await?;
    undo(fs, path).await.map(drop)
}

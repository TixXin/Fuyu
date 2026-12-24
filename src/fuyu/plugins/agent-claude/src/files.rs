use std::sync::Arc;

use fuyu_libs_edits::json;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{At, Edit, Fs, Lasts, Read, Stat, State, Step};
use fuyu_system_relay::{HookLine, Relay};
use serde_json::Value;

use crate::setup::{self, Commands, Found};

pub fn settings_path(configured: &str, from_env: &str, home: &str) -> String {
    let folder = [configured, from_env].into_iter().find(|folder| !folder.trim().is_empty());
    let folder = match folder {
        Some(folder) => folder.replace('\\', "/"),
        None => format!("{}/.claude", home.replace('\\', "/").trim_end_matches('/')),
    };
    format!("{}/settings.json", folder.trim_end_matches('/'))
}

async fn read(fs: &dyn Fs, path: &str) -> Result<Option<String>, String> {
    let found = fs.stat(Caller::default(), Stat { paths: vec![path.to_owned()] }).await.map_err(|failure| failure.to_string())?;
    match found.first().map(|status| status.state) {
        Some(State::Missing) => return Ok(None),
        Some(State::Present) => {}
        _ => return Err(format!("{path} did not answer")),
    }
    let contents = fs
        .read(Caller::default(), Read { path: path.to_owned(), ..Read::default() })
        .await
        .map_err(|failure| failure.to_string())?;
    let bytes = match contents.content {
        Content::Bytes(bytes) => bytes.0,
        Content::Text(text) => text.into_bytes(),
        Content::Blob(_) => return Err(format!("{path} is too big")),
    };
    String::from_utf8(bytes).map(Some).map_err(|_| format!("{path} is not UTF-8"))
}

pub async fn check(fs: Arc<dyn Fs>, path: String, program: String) -> Found {
    match read(&*fs, &path).await {
        Ok(Some(content)) => setup::inspect(&content, &program),
        Ok(None) => Found::Missing,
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

async fn edit(fs: &dyn Fs, path: &str, content: String, undo: Vec<Step>) -> Result<(), String> {
    let edit = Edit { path: path.to_owned(), content, undo, lasts: Lasts::UntilOff };
    fs.edit(Caller::default(), edit).await.map_err(|failure| failure.to_string())
}

async fn undo(fs: &dyn Fs, path: &str) -> Result<(), String> {
    let undone = fs.undo(Caller::default(), At { path: path.to_owned() }).await;
    undone.map(drop).map_err(|failure| failure.to_string())
}

pub async fn install(fs: Arc<dyn Fs>, relay: Arc<dyn Relay>, path: String, program: String) -> Result<(), String> {
    let commands = commands(&*relay).await?;
    let original = read(&*fs, &path).await?.unwrap_or_default();
    let installed = setup::install(&original, &program, &commands)?;
    let mut back = vec![cut(&program)];
    for one in installed.replaced {
        let item: Value = serde_json::from_str(&one.entry).map_err(|error| error.to_string())?;
        back.push(Step::PutItem { under: vec!["hooks".to_owned(), one.event], item });
    }
    edit(&*fs, &path, installed.content, back).await
}

pub async fn uninstall(fs: Arc<dyn Fs>, path: String, program: String) -> Result<(), String> {
    undo(&*fs, &path).await?;
    let Some(mut content) = read(&*fs, &path).await? else { return Ok(()) };
    let left = setup::left(&content, &program)?;
    if left.is_empty() {
        return Ok(());
    }
    for command in &left {
        content = json::cut(&content, &["hooks"], command).map_err(|error| error.to_string())?;
    }
    edit(&*fs, &path, content, left.iter().map(|command| cut(command)).collect()).await?;
    undo(&*fs, &path).await
}

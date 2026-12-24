use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{At, Fs, Put, Read, Remove, Stat, State};
use fuyu_system_relay::{HookLine, Relay};
use serde::{Deserialize, Serialize};

use crate::setup::{self, Commands, Found, Replaced};

const BACKUP: &str = "settings.backup.json";
const BEFORE: &str = "settings.before.json";

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Before {
    path: String,
    content: Option<String>,
    folder_made: bool,
}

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

async fn write(fs: &dyn Fs, path: &str, content: String) -> Result<(), String> {
    let put = Put { path: path.to_owned(), content: Content::Text(content) };
    fs.write(Caller::default(), put).await.map_err(|failure| failure.to_string())
}

pub async fn check(fs: Arc<dyn Fs>, path: String, program: String) -> Found {
    match read(&*fs, &path).await {
        Ok(Some(content)) => setup::inspect(&content, &program),
        Ok(None) => Found::Missing,
        Err(_) => Found::Broken,
    }
}

async fn present(fs: &dyn Fs, path: &str) -> bool {
    let found = fs.stat(Caller::default(), Stat { paths: vec![path.to_owned()] }).await;
    found.is_ok_and(|found| found.first().is_some_and(|status| status.state == State::Present))
}

async fn before(fs: &dyn Fs, path: &str) -> Option<Before> {
    let text = read(fs, BEFORE).await.ok().flatten()?;
    serde_json::from_str::<Before>(&text).ok().filter(|before| before.path == path)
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

pub async fn install(
    fs: Arc<dyn Fs>,
    relay: Arc<dyn Relay>,
    path: String,
    program: String,
) -> Result<Vec<Replaced>, String> {
    let commands = commands(&*relay).await?;
    let original = read(&*fs, &path).await?;
    let installed = setup::install(original.as_deref().unwrap_or_default(), &program, &commands)?;
    let untouched = original.as_deref().is_none_or(|content| setup::inspect(content, &program) == Found::Missing);
    let mut folder_made = false;
    match &original {
        Some(original) => write(&*fs, BACKUP, original.clone()).await?,
        None => {
            if let Some((folder, _)) = path.rsplit_once('/') {
                folder_made = !present(&*fs, folder).await;
                let folder = At { path: folder.to_owned() };
                fs.create_dir(Caller::default(), folder).await.map_err(|failure| failure.to_string())?;
            }
        }
    }
    if untouched {
        let before = Before { path: path.clone(), content: original, folder_made };
        write(&*fs, BEFORE, serde_json::to_string(&before).map_err(|error| error.to_string())?).await?;
    }
    write(&*fs, &path, installed.content).await?;
    Ok(installed.replaced)
}

pub async fn uninstall(fs: Arc<dyn Fs>, path: String, program: String, restore: Vec<Replaced>) -> Result<(), String> {
    let Some(original) = read(&*fs, &path).await? else { return Ok(()) };
    let Some(content) = setup::uninstall(&original, &program, &restore)? else { return Ok(()) };
    let before = before(&*fs, &path).await;
    write(&*fs, BACKUP, original).await?;
    match before {
        Some(Before { content: None, folder_made, .. }) if setup::same(&content, "{}") => {
            remove(&*fs, &path).await?;
            if folder_made
                && let Some((folder, _)) = path.rsplit_once('/')
            {
                let _ = remove(&*fs, folder).await;
            }
            Ok(())
        }
        Some(Before { content: Some(first), .. }) if setup::same(&content, &first) => write(&*fs, &path, first).await,
        _ => write(&*fs, &path, content).await,
    }
}

async fn remove(fs: &dyn Fs, path: &str) -> Result<(), String> {
    let gone = Remove { path: path.to_owned(), ..Remove::default() };
    fs.remove(Caller::default(), gone).await.map_err(|failure| failure.to_string())
}

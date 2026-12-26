use std::sync::Arc;

use fuyu_libs_edits::{block, json};
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{At, Edit, Kind, Lasts, Put, Read, Stat, State, Step};
use fuyu_system_relay::HookLine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::model::{QUESTION_TOOL, WATCHED_TOOL};
use crate::services::{Fs, Relay};

pub const PLUGIN_DIR_NAME: &str = "fuyu-next";
pub const OLD_STATUS_NAME: &str = "fuyu";
pub const OLD_APPROVAL_NAME: &str = "fuyu-antigravity-approval";
pub const HOOK_TIMEOUT_SECONDS: u64 = 150;
pub const SET_ASIDE: &str = ".before-fuyu-next";
pub const STATUSLINE_NEXT_FILE: &str = "antigravity-statusline-next.txt";

pub const MARKER_BEGIN: &str = "<!-- fuyu: reply marker v5 -->";
pub const MARKER_END: &str = "<!-- /fuyu: reply marker -->";
const MARKER_BODY: &str = "## Reply status marker (added by Fuyu)\n\n\
End every reply with one extra line that holds only one of these characters, so Fuyu can show what this session is waiting for:\n\n\
- `↩` the next step is the user's: you asked a question, offered options or a next step (\"want me to…?\"), asked them to do something and tell you, or need their decision, approval or input\n\
- `⋯` nothing is needed from the user yet: you ended the turn only to wait for a background task you started (a background command, a subagent, a monitor, a scheduled wake-up) that will wake you\n\
- `✓` the work the user asked for is finished, nothing is left for them to answer or decide, and nothing you started is still running\n\n\
When more than one fits, `↩` wins over `⋯`, and `⋯` over `✓`. When unsure, use `↩`.\n\n\
Write the character alone on the last line, without backticks, and nothing after it.";

const CHANGED: &str = "changed";
const RETRIES: usize = 2;
const MOST_COPIES: usize = 99;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Found {
    #[default]
    Unknown,
    Absent,
    Disabled,
    Missing,
    Ours,
    Partial,
    Old,
    Broken,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookSpec {
    pub gemini: String,
    pub fuyu_home: String,
    pub program: String,
    pub stops_commands: bool,
    pub reply_marker: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Commands {
    start: String,
    running: String,
    ask: String,
    answered: String,
    stop: String,
    approval: String,
    statusline: String,
}

pub fn gemini_dir(configured: &str, home: &str) -> String {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        trimmed.replace('\\', "/").trim_end_matches('/').to_owned()
    } else if home.trim().is_empty() {
        String::new()
    } else {
        format!("{}/.gemini", home.replace('\\', "/").trim_end_matches('/'))
    }
}

pub fn fuyu_home_of_program(program: &str) -> String {
    let norm = program.replace('\\', "/");
    if let Some((before_bin, _)) = norm.rsplit_once("/bin/") {
        before_bin.to_owned()
    } else {
        norm.rsplit_once('/').map_or(String::new(), |(dir, _)| dir.to_owned())
    }
}

fn plugin_dir(gemini: &str) -> String {
    format!("{gemini}/config/plugins/{PLUGIN_DIR_NAME}")
}

fn plugin_manifest_path(gemini: &str) -> String {
    format!("{}/plugin.json", plugin_dir(gemini))
}

fn plugin_hooks_path(gemini: &str) -> String {
    format!("{}/hooks.json", plugin_dir(gemini))
}

pub fn rules_path(gemini: &str) -> String {
    format!("{}/rules/AGENTS.md", plugin_dir(gemini))
}

fn antigravity_config_path(gemini: &str) -> String {
    format!("{gemini}/config/config.json")
}

fn old_status_hooks_path(gemini: &str) -> String {
    format!("{gemini}/config/plugins/{OLD_STATUS_NAME}/hooks.json")
}

fn old_top_hooks_path(gemini: &str) -> String {
    format!("{gemini}/config/hooks.json")
}

fn old_approval_hooks_path(gemini: &str) -> String {
    format!("{gemini}/config/plugins/{OLD_APPROVAL_NAME}/hooks.json")
}

fn cli_dir(gemini: &str) -> String {
    format!("{gemini}/antigravity-cli")
}

fn cli_settings_path(gemini: &str) -> String {
    format!("{}/settings.json", cli_dir(gemini))
}

pub async fn read_text(fs: &dyn Fs, path: &str) -> Result<Option<String>, String> {
    let found = fs
        .stat(Caller::default(), Stat { paths: vec![path.to_owned()] })
        .await
        .map_err(|failure| failure.to_string())?;
    match found.first().map(|status| (status.state, status.kind)) {
        Some((State::Missing, _)) => return Ok(None),
        Some((State::Present, Some(Kind::File))) => {}
        Some((State::Present, _)) => return Err(format!("{path} is not a file")),
        _ => return Err(format!("{path} did not answer")),
    }
    let contents = fs
        .read(
            Caller::default(),
            Read {
                path: path.to_owned(),
                ..Read::default()
            },
        )
        .await
        .map_err(|failure| failure.to_string())?;
    let bytes = match contents.content {
        Content::Bytes(bytes) => bytes.0,
        Content::Text(text) => text.into_bytes(),
        Content::Blob(_) => return Err(format!("{path} is too big")),
    };
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| format!("{path} is not UTF-8"))
}

async fn dir_exists(fs: &dyn Fs, path: &str) -> bool {
    let Ok(found) = fs.stat(Caller::default(), Stat { paths: vec![path.to_owned()] }).await else {
        return false;
    };
    found
        .first()
        .is_some_and(|st| st.state == State::Present && st.kind == Some(Kind::Dir))
}

async fn set_aside(fs: &dyn Fs, path: &str, content: &str) -> Result<(), String> {
    for number in 1..=MOST_COPIES {
        let copy = match number {
            1 => format!("{path}{SET_ASIDE}"),
            _ => format!("{path}{SET_ASIDE}-{number}"),
        };
        match read_text(fs, &copy).await {
            Ok(None) => {
                let put = Put {
                    path: copy,
                    content: Content::Text(content.to_owned()),
                };
                return fs
                    .write(Caller::default(), put)
                    .await
                    .map_err(|failure| failure.to_string());
            }
            Ok(Some(kept)) if kept == content => return Ok(()),
            Ok(Some(_)) | Err(_) => {}
        }
    }
    Err(format!("{path} already has {MOST_COPIES} copies beside it"))
}

async fn edit_file(fs: &dyn Fs, path: &str, from: String, content: String, undo: Vec<Step>) -> Result<(), String> {
    let req = Edit {
        path: path.to_owned(),
        content,
        undo,
        lasts: Lasts::UntilOff,
        from: Some(from),
    };
    fs.edit(Caller::default(), req)
        .await
        .map_err(|failure| if failure.code == "busy" { CHANGED.to_owned() } else { failure.to_string() })
}

async fn undo_file(fs: &dyn Fs, path: &str) -> Result<bool, String> {
    fs.undo(Caller::default(), At { path: path.to_owned() })
        .await
        .map_err(|failure| failure.to_string())
}

async fn commands(relay: &dyn Relay) -> Result<Commands, String> {
    let line = async |args: &[&str]| {
        let req = HookLine {
            args: args.iter().map(|s| (*s).to_owned()).collect(),
        };
        relay
            .hook_line(Caller::default(), req)
            .await
            .map(|cmd| cmd.command)
            .map_err(|failure| failure.to_string())
    };
    Ok(Commands {
        start: line(&["status", "antigravity", "start"]).await?,
        running: line(&["status", "antigravity", "running"]).await?,
        ask: line(&["status", "antigravity", "ask"]).await?,
        answered: line(&["status", "antigravity", "answered"]).await?,
        stop: line(&["status", "antigravity", "stop"]).await?,
        approval: line(&["approval", "antigravity"]).await?,
        statusline: line(&["statusline", "antigravity"]).await?,
    })
}

pub fn manifest_value() -> Value {
    json!({
        "name": PLUGIN_DIR_NAME,
        "displayName": "Fuyu",
        "version": env!("CARGO_PKG_VERSION"),
        "managedBy": "fuyu",
        "description": "Shows Antigravity sessions on the Fuyu island and routes command approvals.",
        "author": { "name": "Fuyu", "url": "https://fuyu.tix.xin" },
        "homepage": "https://fuyu.tix.xin",
    })
}

fn manifest_undo_steps() -> Vec<Step> {
    ["name", "displayName", "version", "managedBy", "description", "author", "homepage"]
        .into_iter()
        .map(|key| Step::PutKey { at: vec![key.to_owned()] })
        .collect()
}

fn expected_hook_group(cmds: &Commands, stops_commands: bool) -> Value {
    let handler = |command: &str, timeout: u64| {
        json!({
            "type": "command",
            "command": command,
            "timeout": timeout,
        })
    };
    let mut pre_tool = vec![json!({
        "matcher": QUESTION_TOOL,
        "hooks": [handler(&cmds.ask, 5)],
    })];
    if stops_commands {
        pre_tool.push(json!({
            "matcher": WATCHED_TOOL,
            "hooks": [handler(&cmds.approval, HOOK_TIMEOUT_SECONDS)],
        }));
    }
    json!({
        "enabled": true,
        "SessionStart": [handler(&cmds.start, 5)],
        "PreInvocation": [handler(&cmds.running, 5)],
        "PreToolUse": pre_tool,
        "PostToolUse": [{
            "matcher": QUESTION_TOOL,
            "hooks": [handler(&cmds.answered, 5)],
        }],
        "Stop": [handler(&cmds.stop, 10)],
    })
}

fn is_our_statusline(cmd: &str) -> bool {
    cmd.contains("relay statusline antigravity")
}

fn is_old_statusline(cmd: &str) -> bool {
    cmd.contains("fuyu-antigravity-statusline")
}

fn has_marker_block(text: &str) -> bool {
    text.lines().any(|l| l.trim() == MARKER_BEGIN) && text.lines().any(|l| l.trim() == MARKER_END)
}

async fn is_disabled_in_antigravity(fs: &dyn Fs, gemini: &str, has_ours: bool) -> Result<bool, String> {
    let Some(text) = read_text(fs, &antigravity_config_path(gemini)).await? else {
        return Ok(false);
    };
    if text.trim().is_empty() {
        return Ok(false);
    }
    let val = json::read(&text).map_err(|err| err.to_string())?;
    if val["plugins"][PLUGIN_DIR_NAME]["enabled"] == Value::Bool(false) {
        return Ok(true);
    }
    if !has_ours && val["plugins"][OLD_STATUS_NAME]["enabled"] == Value::Bool(false) {
        return Ok(true);
    }
    Ok(false)
}

async fn has_nonempty_key(fs: &dyn Fs, path: &str, key: &str) -> Result<bool, String> {
    let Some(text) = read_text(fs, path).await? else {
        return Ok(false);
    };
    if text.trim().is_empty() {
        return Ok(false);
    }
    Ok(json::get(&text, &[key]).map_err(|err| err.to_string())?.is_some())
}

pub async fn check(fs: Arc<dyn Fs>, relay: Arc<dyn Relay>, spec: HookSpec) -> Found {
    if spec.gemini.is_empty() || !dir_exists(&*fs, &spec.gemini).await {
        return Found::Absent;
    }
    let Ok(cmds) = commands(&*relay).await else {
        return Found::Broken;
    };
    let hooks_file = match read_text(&*fs, &plugin_hooks_path(&spec.gemini)).await {
        Ok(file) => file,
        Err(_) => return Found::Broken,
    };
    let our_group = match &hooks_file {
        Some(text) if !text.trim().is_empty() => match json::get(text, &[PLUGIN_DIR_NAME]) {
            Ok(group) => group,
            Err(_) => return Found::Broken,
        },
        _ => None,
    };
    match is_disabled_in_antigravity(&*fs, &spec.gemini, our_group.is_some()).await {
        Ok(true) => return Found::Disabled,
        Ok(false) => {}
        Err(_) => return Found::Broken,
    }
    let old_present = match (
        has_nonempty_key(&*fs, &old_status_hooks_path(&spec.gemini), OLD_STATUS_NAME).await,
        has_nonempty_key(&*fs, &old_top_hooks_path(&spec.gemini), OLD_STATUS_NAME).await,
        has_nonempty_key(&*fs, &old_approval_hooks_path(&spec.gemini), OLD_APPROVAL_NAME).await,
    ) {
        (Ok(a), Ok(b), Ok(c)) => a || b || c,
        _ => return Found::Broken,
    };
    let mut old_cli_statusline = false;
    let mut cli_synced = true;
    if dir_exists(&*fs, &cli_dir(&spec.gemini)).await {
        match read_text(&*fs, &cli_settings_path(&spec.gemini)).await {
            Ok(Some(text)) if !text.trim().is_empty() => match json::read(&text) {
                Ok(val) => {
                    let cmd = val["statusLine"]["command"].as_str().unwrap_or("");
                    if is_old_statusline(cmd) {
                        old_cli_statusline = true;
                        cli_synced = false;
                    } else if our_group.is_some() && !cmd.is_empty() && is_our_statusline(cmd) && cmd != cmds.statusline {
                        cli_synced = false;
                    }
                }
                Err(_) => return Found::Broken,
            },
            Ok(_) => {}
            Err(_) => return Found::Broken,
        }
    }
    if old_present || old_cli_statusline {
        return Found::Old;
    }
    let Some(group) = our_group else {
        return Found::Missing;
    };
    let manifest_ok = match read_text(&*fs, &plugin_manifest_path(&spec.gemini)).await {
        Ok(Some(text)) => json::read(&text).is_ok_and(|val| val["name"] == PLUGIN_DIR_NAME),
        Ok(None) => false,
        Err(_) => return Found::Broken,
    };
    let marker_ok = match read_text(&*fs, &rules_path(&spec.gemini)).await {
        Ok(Some(text)) => has_marker_block(&text) == spec.reply_marker,
        Ok(None) => !spec.reply_marker,
        Err(_) => return Found::Broken,
    };
    let expected = expected_hook_group(&cmds, spec.stops_commands);
    if group == expected && manifest_ok && marker_ok && cli_synced {
        Found::Ours
    } else {
        Found::Partial
    }
}

async fn retire_old_key(fs: &dyn Fs, path: &str, key: &str, taken: &mut Vec<String>) -> Result<(), String> {
    let Some(original) = read_text(fs, path).await? else {
        return Ok(());
    };
    if original.trim().is_empty() {
        return Ok(());
    }
    let Some(existing) = json::get(&original, &[key]).map_err(|err| err.to_string())? else {
        return Ok(());
    };
    set_aside(fs, path, &original).await?;
    let next = json::remove(&original, &[key]).map_err(|err| err.to_string())?;
    let formatted = if next.trim().is_empty() { "{}\n".to_owned() } else { next };
    edit_file(
        fs,
        path,
        original,
        formatted,
        vec![Step::PutKey { at: vec![key.to_owned()] }],
    )
    .await?;
    taken.push(format!("{path}:{key}={existing}"));
    Ok(())
}

async fn sync_cli_statusline(fs: &dyn Fs, spec: &HookSpec, cmds: &Commands, taken: &mut Vec<String>) -> Result<(), String> {
    if !dir_exists(fs, &cli_dir(&spec.gemini)).await {
        return Ok(());
    }
    let path = cli_settings_path(&spec.gemini);
    let original = read_text(fs, &path).await?.unwrap_or_default();
    let val = if original.trim().is_empty() {
        json!({})
    } else {
        json::read(&original).map_err(|err| err.to_string())?
    };
    let prev_cmd = val["statusLine"]["command"].as_str().map(str::to_owned);
    let was_old = prev_cmd.as_deref().is_some_and(is_old_statusline);
    if was_old {
        set_aside(fs, &path, &original).await?;
        taken.push(format!("{path}:statusLine"));
    }
    let had_user_cmd = prev_cmd
        .as_deref()
        .is_some_and(|cmd| !cmd.trim().is_empty() && !is_our_statusline(cmd) && !is_old_statusline(cmd));
    if had_user_cmd
        && !spec.fuyu_home.is_empty()
        && let Some(user_cmd) = &prev_cmd
    {
        let next_path = format!("{}/{STATUSLINE_NEXT_FILE}", spec.fuyu_home);
        let _ = fs
            .write(
                Caller::default(),
                Put {
                    path: next_path,
                    content: Content::Text(format!("{user_cmd}\n")),
                },
            )
            .await;
    }
    let next_exists = !spec.fuyu_home.is_empty()
        && read_text(fs, &format!("{}/{STATUSLINE_NEXT_FILE}", spec.fuyu_home))
            .await
            .ok()
            .flatten()
            .is_some_and(|s| !s.trim().is_empty());
    let mut line_obj = val["statusLine"].as_object().cloned().unwrap_or_default();
    if !had_user_cmd && !next_exists {
        line_obj
            .entry("stack_with_default".to_owned())
            .or_insert_with(|| json!(true));
    }
    line_obj.insert("type".to_owned(), json!("command"));
    line_obj.insert("command".to_owned(), json!(cmds.statusline));
    let new_line = Value::Object(line_obj);
    if val.get("statusLine") == Some(&new_line) {
        return Ok(());
    }
    let updated = if original.trim().is_empty() {
        format!("{}\n", serde_json::to_string_pretty(&json!({ "statusLine": new_line })).map_err(|e| e.to_string())?)
    } else {
        json::set(&original, &["statusLine"], &new_line).map_err(|err| err.to_string())?
    };
    edit_file(
        fs,
        &path,
        original,
        updated,
        vec![Step::PutKey { at: vec!["statusLine".to_owned()] }],
    )
    .await
}

async fn sync_reply_marker(fs: &dyn Fs, gemini: &str, enabled: bool) -> Result<(), String> {
    let path = rules_path(gemini);
    if !enabled {
        let _ = undo_file(fs, &path).await?;
        if let Some(original) = read_text(fs, &path).await?
            && has_marker_block(&original)
        {
            let cut = block::cut(&original, MARKER_BEGIN, MARKER_END).map_err(|err| err.to_string())?;
            edit_file(
                fs,
                &path,
                original,
                cut,
                vec![Step::CutBlock {
                    begin: MARKER_BEGIN.to_owned(),
                    end: MARKER_END.to_owned(),
                }],
            )
            .await?;
            let _ = undo_file(fs, &path).await?;
        }
        return Ok(());
    }
    let original = read_text(fs, &path).await?.unwrap_or_default();
    let updated = block::put(&original, MARKER_BEGIN, MARKER_END, MARKER_BODY).map_err(|err| err.to_string())?;
    if updated == original && !original.is_empty() {
        return Ok(());
    }
    edit_file(
        fs,
        &path,
        original,
        updated,
        vec![Step::CutBlock {
            begin: MARKER_BEGIN.to_owned(),
            end: MARKER_END.to_owned(),
        }],
    )
    .await
}

async fn install_once(fs: &dyn Fs, cmds: &Commands, spec: &HookSpec) -> Result<Vec<String>, String> {
    if spec.gemini.is_empty() || !dir_exists(fs, &spec.gemini).await {
        return Err("~/.gemini does not exist".to_owned());
    }
    let mut taken = Vec::new();
    retire_old_key(fs, &old_status_hooks_path(&spec.gemini), OLD_STATUS_NAME, &mut taken).await?;
    retire_old_key(fs, &old_top_hooks_path(&spec.gemini), OLD_STATUS_NAME, &mut taken).await?;
    retire_old_key(fs, &old_approval_hooks_path(&spec.gemini), OLD_APPROVAL_NAME, &mut taken).await?;

    let manifest_path = plugin_manifest_path(&spec.gemini);
    let manifest_before = read_text(fs, &manifest_path).await?.unwrap_or_default();
    let manifest_content = format!(
        "{}\n",
        serde_json::to_string_pretty(&manifest_value()).map_err(|err| err.to_string())?
    );
    if manifest_before != manifest_content {
        if !manifest_before.trim().is_empty() {
            let _ = json::read(&manifest_before).map_err(|err| err.to_string())?;
        }
        edit_file(fs, &manifest_path, manifest_before, manifest_content, manifest_undo_steps()).await?;
    }

    let hooks_path = plugin_hooks_path(&spec.gemini);
    let hooks_before = read_text(fs, &hooks_path).await?.unwrap_or_default();
    let group = expected_hook_group(cmds, spec.stops_commands);
    let hooks_content = if hooks_before.trim().is_empty() {
        format!(
            "{}\n",
            serde_json::to_string_pretty(&json!({ PLUGIN_DIR_NAME: group })).map_err(|err| err.to_string())?
        )
    } else {
        json::set(&hooks_before, &[PLUGIN_DIR_NAME], &group).map_err(|err| err.to_string())?
    };
    if hooks_before != hooks_content {
        edit_file(
            fs,
            &hooks_path,
            hooks_before,
            hooks_content,
            vec![Step::PutKey { at: vec![PLUGIN_DIR_NAME.to_owned()] }],
        )
        .await?;
    }

    sync_reply_marker(fs, &spec.gemini, spec.reply_marker).await?;
    sync_cli_statusline(fs, spec, cmds, &mut taken).await?;
    Ok(taken)
}

pub async fn install(fs: Arc<dyn Fs>, relay: Arc<dyn Relay>, spec: HookSpec) -> Result<Vec<String>, String> {
    let cmds = commands(&*relay).await?;
    let mut tries = 0;
    let mut collected = Vec::new();
    loop {
        match install_once(&*fs, &cmds, &spec).await {
            Ok(mut taken) => {
                collected.append(&mut taken);
                return Ok(collected);
            }
            Err(reason) if reason == CHANGED && tries < RETRIES => tries += 1,
            Err(reason) => return Err(reason),
        }
    }
}

async fn clear_untracked_key(fs: &dyn Fs, path: &str, key: &str) -> Result<(), String> {
    let Some(original) = read_text(fs, path).await? else {
        return Ok(());
    };
    if original.trim().is_empty() {
        return Ok(());
    }
    if json::get(&original, &[key]).map_err(|err| err.to_string())?.is_none() {
        return Ok(());
    }
    let next = json::remove(&original, &[key]).map_err(|err| err.to_string())?;
    let formatted = if next.trim().is_empty() { "{}\n".to_owned() } else { next };
    edit_file(
        fs,
        path,
        original,
        formatted,
        vec![Step::PutKey { at: vec![key.to_owned()] }],
    )
    .await?;
    let _ = undo_file(fs, path).await?;
    Ok(())
}

async fn uninstall_once(fs: &dyn Fs, gemini: &str) -> Result<(), String> {
    if gemini.is_empty() {
        return Ok(());
    }
    let rules = rules_path(gemini);
    let hooks = plugin_hooks_path(gemini);
    let manifest = plugin_manifest_path(gemini);
    let cli = cli_settings_path(gemini);
    let old_status = old_status_hooks_path(gemini);
    let old_top = old_top_hooks_path(gemini);
    let old_approval = old_approval_hooks_path(gemini);

    sync_reply_marker(fs, gemini, false).await?;
    let _ = undo_file(fs, &hooks).await?;
    clear_untracked_key(fs, &hooks, PLUGIN_DIR_NAME).await?;

    let rules_left = read_text(fs, &rules)
        .await
        .ok()
        .flatten()
        .is_some_and(|text| !text.trim().is_empty());
    if !rules_left {
        let _ = undo_file(fs, &manifest).await?;
    }

    let _ = undo_file(fs, &cli).await?;
    let _ = undo_file(fs, &old_status).await?;
    let _ = undo_file(fs, &old_top).await?;
    let _ = undo_file(fs, &old_approval).await?;
    Ok(())
}

pub async fn uninstall(fs: Arc<dyn Fs>, gemini: String) -> Result<(), String> {
    let mut tries = 0;
    loop {
        match uninstall_once(&*fs, &gemini).await {
            Err(reason) if reason == CHANGED && tries < RETRIES => tries += 1,
            done => return done,
        }
    }
}

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::SystemTime,
};

use serde_json::{json, Value};

use super::antigravity_statusline::{self, StatuslineContext};
use super::codex_hooks::{agent_running_command_with, agent_status_command};
use super::context_window::{antigravity_percent, antigravity_window};
use super::harness::{Harness, HookEnv, Hooks, StatusLight};
use super::hooks_state::HookInstallState;
use super::markers::AGENT_RUNNING_STALE_AFTER_MS;
use super::reply_text::reply_ending;
use super::session_scan::{pick_title, read_tail};
use super::sessions::{session_phase, AgentSessionSummary, TurnState};
use super::snapshot::system_time_to_unix_millis;
use super::title::{display_title, folder_title, prompt_title, tag_content};
use super::tool_call::{antigravity_tool_call, ToolCall};
use super::write_text_file;

pub(super) const PROVIDER: &str = "antigravity";
const SAVED_DIR: &str = "agent-antigravity";
const DATA_DIRS: [&str; 3] = ["antigravity", "antigravity-ide", "antigravity-cli"];
const HOOK_NAME: &str = "fuyu";
pub(super) const QUESTION_TOOL: &str = "ask_question";
const MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;
const MAX_CACHED_FILES: usize = 128;
const SESSION_CACHE_TTL_MS: i64 = 10 * 60 * 1000;
const HEAD_READ_BYTES: u64 = 512 * 1024;
const HEAD_READ_LINES: usize = 16;
const EFFORTS: [&str; 6] = ["minimal", "low", "medium", "high", "xhigh", "max"];

type Stamp = (u64, Option<SystemTime>);

static SESSION_CACHE: Mutex<SessionCache> = Mutex::new(SessionCache::new());

pub(super) const HARNESS: Harness = Harness {
    id: PROVIDER,
    hooks: Some(Hooks {
        install: install_hooks,
        check: hooks_state,
        uninstall: uninstall_hooks,
    }),
    status_light: Some(StatusLight {
        running_marker: "agent-antigravity-running.flag",
        running_hold: "agent-antigravity-running-hold.flag",
        saved_inputs: &[],
    }),
    sessions: Some(super::antigravity_remote::read_sessions),
    remote: Some(super::antigravity_remote::REMOTE_FILES),
};

struct Saved {
    at: i64,
    state: TurnState,
    input: HookInput,
    path: PathBuf,
}

#[derive(Clone)]
struct HookInput {
    conversation_id: String,
    cwd: Option<String>,
    prompt: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    brain_dir: Option<PathBuf>,
    transcript_path: Option<PathBuf>,
    tool: Option<ToolCall>,
}

struct CachedEntry<T> {
    stamp: Stamp,
    value: T,
    last_seen_ms: i64,
}

#[derive(Clone, Default)]
struct TranscriptTail {
    last_message: Option<String>,
    reply_marker: Option<&'static str>,
    reply_asks: bool,
    running_tool: Option<ToolCall>,
    context_tokens: Option<u64>,
    context_model: Option<String>,
}

#[derive(Default)]
struct TranscriptEntry {
    head: Option<Option<HeadKind>>,
    tail: Option<TranscriptTail>,
}

struct SessionCache {
    hooks: Option<HashMap<PathBuf, CachedEntry<Option<HookInput>>>>,
    annotations: Option<HashMap<PathBuf, CachedEntry<Annotation>>>,
    transcripts: Option<HashMap<PathBuf, CachedEntry<TranscriptEntry>>>,
}

impl SessionCache {
    const fn new() -> Self {
        Self { hooks: None, annotations: None, transcripts: None }
    }

    fn hook_input(&mut self, path: &Path, stamp: Stamp, now: i64) -> Option<HookInput> {
        load_cached(&mut self.hooks, path, stamp, now, read_hook_input).flatten()
    }

    fn annotation(&mut self, path: &Path, now: i64) -> Option<Annotation> {
        let Some(stamp) = file_stamp(path) else {
            if let Some(entries) = &mut self.annotations {
                entries.remove(path);
            }
            return None;
        };
        load_cached(&mut self.annotations, path, stamp, now, |p| {
            fs::read_to_string(p).ok().map(|text| parse_annotation(&text))
        })
    }

    fn transcript_entry(&mut self, path: &Path, stamp: Stamp, now: i64) -> &mut TranscriptEntry {
        let entries = self.transcripts.get_or_insert_with(HashMap::new);
        let cached = entries.entry(path.to_path_buf()).or_insert_with(|| CachedEntry {
            stamp,
            value: TranscriptEntry::default(),
            last_seen_ms: now,
        });
        if cached.stamp != stamp {
            cached.stamp = stamp;
            cached.value = TranscriptEntry::default();
        }
        cached.last_seen_ms = now;
        &mut cached.value
    }

    fn transcript_head(&mut self, path: &Path, now: i64) -> Option<HeadKind> {
        let Some((resolved, stamp)) = resolve_head_transcript(path) else {
            if let Some(entries) = &mut self.transcripts {
                entries.remove(path);
                entries.remove(&path.with_file_name("transcript.jsonl"));
            }
            return None;
        };
        let entry = self.transcript_entry(&resolved, stamp, now);
        if let Some(head) = &entry.head {
            return head.clone();
        }
        let head = read_transcript_head(&resolved)?;
        entry.head = Some(head.clone());
        head
    }

    fn transcript_tail(&mut self, path: &Path, now: i64) -> Option<TranscriptTail> {
        let Some(stamp) = file_stamp(path) else {
            if let Some(entries) = &mut self.transcripts {
                entries.remove(path);
            }
            return None;
        };
        Some(
            self.transcript_entry(path, stamp, now)
                .tail
                .get_or_insert_with(|| read_transcript_tail(path))
                .clone(),
        )
    }

    fn prune(&mut self, saved_dir: &Path, seen_hooks: &HashSet<PathBuf>, now: i64) {
        prune_map(&mut self.hooks, now, |path| path.parent() != Some(saved_dir) || seen_hooks.contains(path));
        prune_map(&mut self.annotations, now, |_| true);
        prune_map(&mut self.transcripts, now, |_| true);
    }
}

fn load_cached<T: Clone>(
    map: &mut Option<HashMap<PathBuf, CachedEntry<T>>>,
    path: &Path,
    stamp: Stamp,
    now: i64,
    read: impl FnOnce(&Path) -> Option<T>,
) -> Option<T> {
    let entries = map.get_or_insert_with(HashMap::new);
    if let Some(cached) = entries.get_mut(path).filter(|cached| cached.stamp == stamp) {
        cached.last_seen_ms = now;
        return Some(cached.value.clone());
    }
    let value = read(path)?;
    entries.insert(path.to_path_buf(), CachedEntry { stamp, value: value.clone(), last_seen_ms: now });
    Some(value)
}

fn prune_map<T>(map: &mut Option<HashMap<PathBuf, CachedEntry<T>>>, now: i64, keep: impl Fn(&Path) -> bool) {
    let Some(entries) = map else {
        return;
    };
    for cached in entries.values_mut() {
        if cached.last_seen_ms > now {
            cached.last_seen_ms = now;
        }
    }
    entries.retain(|path, cached| keep(path) && now.saturating_sub(cached.last_seen_ms) <= SESSION_CACHE_TTL_MS);
    if entries.len() > MAX_CACHED_FILES {
        let mut order: Vec<(PathBuf, i64)> = entries.iter().map(|(path, cached)| (path.clone(), cached.last_seen_ms)).collect();
        order.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(&right.0)));
        for (path, _) in order.into_iter().take(entries.len() - MAX_CACHED_FILES) {
            entries.remove(&path);
        }
    }
}

fn file_stamp(path: &Path) -> Option<Stamp> {
    let meta = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
    Some((meta.len(), meta.modified().ok()))
}

fn read_hook_input(path: &Path) -> Option<Option<HookInput>> {
    let text = fs::read_to_string(path).ok()?;
    Some(serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}').trim()).ok().and_then(parse_hook_input))
}

fn parse_hook_input(input: Value) -> Option<HookInput> {
    let conversation_id = text(&input["conversationId"])?;
    let cwd = text(&input["cwd"]).or_else(|| {
        input["workspacePaths"]
            .as_array()
            .and_then(|paths| paths.iter().find_map(text))
            .map(|path| path.strip_prefix("file:///").map(str::to_string).unwrap_or(path))
    });
    let prompt = input["lastUserInput"].as_str().and_then(prompt_title);
    let (model, effort) = text(&input["modelName"]).map(|name| model_and_effort(&name)).unzip();
    let brain_dir = text(&input["artifactDirectoryPath"])
        .as_deref()
        .and_then(brain_root)
        .or_else(|| text(&input["transcriptPath"]).as_deref().and_then(brain_root));
    let transcript_path = text(&input["transcriptPath"]).map(PathBuf::from);
    let tool = antigravity_tool_call(&input["toolCall"]);
    Some(HookInput { conversation_id, cwd, prompt, model, effort: effort.flatten(), brain_dir, transcript_path, tool })
}

#[cfg(test)]
pub(super) fn sessions(app_dir: &Path, now: i64, window_ms: i64) -> Vec<AgentSessionSummary> {
    sessions_at(app_dir, None, true, now, window_ms)
}

pub(super) fn sessions_at(
    app_dir: &Path,
    home_dir: Option<&Path>,
    local: bool,
    now: i64,
    window_ms: i64,
) -> Vec<AgentSessionSummary> {
    let mut cache = SESSION_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    scan_sessions(&mut cache, app_dir, home_dir, local, now, window_ms)
}

fn scan_sessions(
    cache: &mut SessionCache,
    app_dir: &Path,
    home_dir: Option<&Path>,
    local: bool,
    now: i64,
    window_ms: i64,
) -> Vec<AgentSessionSummary> {
    let saved_dir = app_dir.join(SAVED_DIR);
    let may_discard = super::may_change_hook_files();
    let mut seen_hooks: HashSet<PathBuf> = HashSet::new();
    let mut newest: HashMap<String, Saved> = HashMap::new();
    let discard = |path: &Path, seen: &mut HashSet<PathBuf>| {
        if may_discard {
            let _ = fs::remove_file(path);
            seen.remove(path);
        }
    };
    for entry in fs::read_dir(&saved_dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let state = match name.split_once('-') {
            Some(("running", rest)) if rest.ends_with(".json") => TurnState::Working,
            Some(("ask", rest)) if rest.ends_with(".json") => TurnState::AwaitingUser,
            Some(("stop", rest)) if rest.ends_with(".json") => TurnState::Done,
            _ => continue,
        };
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let Ok(modified) = meta.modified() else { continue };
        let Some(at) = system_time_to_unix_millis(modified) else { continue };
        if now - at > MAX_AGE_MS {
            discard(&path, &mut seen_hooks);
            continue;
        }
        seen_hooks.insert(path.clone());
        let Some(input) = cache.hook_input(&path, (meta.len(), Some(modified)), now) else { continue };
        let id = input.conversation_id.clone();
        match newest.get(&id) {
            Some(known) if known.at > at => discard(&path, &mut seen_hooks),
            _ => {
                if let Some(older) = newest.insert(id, Saved { at, state, input, path }) {
                    discard(&older.path, &mut seen_hooks);
                }
            }
        }
    }
    let statusline = local.then(|| antigravity_statusline::read_context_snapshot(app_dir)).flatten();
    let sessions = newest
        .into_iter()
        .filter(|(_, saved)| now - saved.at <= window_ms)
        .filter_map(|(id, saved)| summary(cache, id, &saved, home_dir, local, statusline.as_ref(), now))
        .collect();
    cache.prune(&saved_dir, &seen_hooks, now);
    sessions
}

fn summary(
    cache: &mut SessionCache,
    session_id: String,
    saved: &Saved,
    home_dir: Option<&Path>,
    local: bool,
    statusline: Option<&StatuslineContext>,
    now: i64,
) -> Option<AgentSessionSummary> {
    let input = &saved.input;
    let annotation = read_annotation(cache, input, &session_id, home_dir, local, now);
    if annotation.archived {
        return None;
    }
    let transcript = resolve_transcript_path(input, &session_id, home_dir, local);
    let first_prompt = if annotation.title.is_some() {
        None
    } else {
        match transcript.as_deref().and_then(|path| cache.transcript_head(path, now)) {
            Some(HeadKind::Subagent) => return None,
            Some(HeadKind::Prompt(first)) => first,
            None => input.prompt.clone(),
        }
    };
    let (title, title_source) = pick_title(None, annotation.title, first_prompt, input.cwd.as_deref().and_then(folder_title));
    let tail = transcript
        .as_deref()
        .and_then(|path| cache.transcript_tail(path, now))
        .unwrap_or_default();
    let matched = statusline.filter(|snap| snap.session_id == session_id);
    let context_tokens = tail.context_tokens.or_else(|| matched.and_then(|snap| snap.current_tokens));
    let context_window = matched
        .map(|snap| snap.window_size)
        .or_else(|| tail.context_model.as_deref().or(input.model.as_deref()).and_then(antigravity_window));
    let context_percent = context_tokens.zip(context_window).and_then(|(tokens, window)| antigravity_percent(tokens, window));
    Some(AgentSessionSummary {
        provider: PROVIDER,
        session_id,
        cwd: input.cwd.clone(),
        title,
        title_source,
        model: input.model.clone(),
        effort: input.effort.clone(),
        phase: session_phase(saved.state, now - saved.at, AGENT_RUNNING_STALE_AFTER_MS),
        last_message: tail.last_message,
        reply_marker: tail.reply_marker,
        reply_asks: tail.reply_asks,
        updated_at: saved.at,
        host: None,
        turn_started_at: None,
        last_prompt: input.prompt.clone(),
        current_tool: match saved.state {
            TurnState::AwaitingUser => input.tool.clone(),
            TurnState::Working => tail.running_tool,
            _ => None,
        },
        permission_mode: None,
        subagents: 0,
        background_tasks: 0,
        compacting: false,
        todos: None,
        closed: false,
        remote_host: None,
        parent_id: None,
        context_tokens,
        context_percent,
    })
}

#[derive(Clone, Default)]
struct Annotation {
    title: Option<String>,
    archived: bool,
}

#[derive(Clone)]
enum HeadKind {
    Subagent,
    Prompt(Option<String>),
}

fn brain_root(path: &str) -> Option<PathBuf> {
    Path::new(path)
        .ancestors()
        .find(|ancestor| ancestor.file_name().is_some_and(|name| name == "brain"))
        .and_then(Path::parent)
        .map(Path::to_path_buf)
}

fn valid_session_id(session_id: &str) -> bool {
    !session_id.is_empty() && session_id != "." && session_id != ".." && !session_id.contains(['/', '\\', ':'])
}

fn resolve_transcript_path(input: &HookInput, session_id: &str, home_dir: Option<&Path>, local: bool) -> Option<PathBuf> {
    if local {
        return input.transcript_path.clone();
    }
    if !valid_session_id(session_id) {
        return None;
    }
    let logs = home_dir?.join(".gemini").join("antigravity-cli").join("brain").join(session_id).join(".system_generated").join("logs");
    let full = logs.join("transcript_full.jsonl");
    if full.is_file() { Some(full) } else { Some(logs.join("transcript.jsonl")).filter(|path| path.is_file()) }
}

fn read_annotation(
    cache: &mut SessionCache,
    input: &HookInput,
    session_id: &str,
    home_dir: Option<&Path>,
    local: bool,
    now: i64,
) -> Annotation {
    if !valid_session_id(session_id) {
        return Annotation::default();
    }
    let file_name = format!("{session_id}.pbtxt");
    let mut dirs = Vec::new();
    if local {
        if let Some(dir) = &input.brain_dir {
            dirs.push(dir.clone());
        }
    }
    if let Some(home) = home_dir {
        let gemini = if local { gemini_dir(home) } else { home.join(".gemini") };
        for name in DATA_DIRS {
            let dir = gemini.join(name);
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    dirs.into_iter()
        .find_map(|dir| cache.annotation(&dir.join("annotations").join(&file_name), now))
        .unwrap_or_default()
}

fn parse_annotation(text: &str) -> Annotation {
    let bytes = text.as_bytes();
    let mut out = Annotation::default();
    let mut index = 0;
    let mut depth = 0usize;
    while let Some(&byte) = bytes.get(index) {
        if byte.is_ascii_whitespace() {
            index += 1;
        } else if byte == b'{' {
            depth += 1;
            index += 1;
        } else if byte == b'}' {
            depth = depth.saturating_sub(1);
            index += 1;
        } else if byte == b'"' || byte == b'\'' {
            let _ = read_pbtxt_string(bytes, &mut index);
        } else if depth == 0 && (byte.is_ascii_alphabetic() || byte == b'_') {
            let key = read_ident(bytes, &mut index);
            skip_ws(bytes, &mut index);
            if bytes.get(index) == Some(&b':') {
                index += 1;
                skip_ws(bytes, &mut index);
            }
            if key == "title" && matches!(bytes.get(index), Some(b'"' | b'\'')) {
                let raw = read_pbtxt_string(bytes, &mut index);
                out.title = display_title(&raw);
            } else if key == "archived" && read_ident(bytes, &mut index) == "true" {
                out.archived = true;
            }
        } else {
            index += 1;
        }
    }
    out
}

fn skip_ws(bytes: &[u8], index: &mut usize) {
    while bytes.get(*index).is_some_and(u8::is_ascii_whitespace) {
        *index += 1;
    }
}

fn read_ident<'a>(bytes: &'a [u8], index: &mut usize) -> &'a str {
    let start = *index;
    while bytes
        .get(*index)
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
    {
        *index += 1;
    }
    std::str::from_utf8(&bytes[start..*index]).unwrap_or_default()
}

fn read_pbtxt_string(bytes: &[u8], index: &mut usize) -> String {
    let Some(&quote) = bytes.get(*index) else {
        return String::new();
    };
    *index += 1;
    let mut out = Vec::new();
    while let Some(&byte) = bytes.get(*index) {
        *index += 1;
        if byte == quote {
            break;
        }
        if byte != b'\\' {
            out.push(byte);
            continue;
        }
        let Some(&esc) = bytes.get(*index) else {
            out.push(b'\\');
            break;
        };
        match esc {
            b'n' => { *index += 1; out.push(b'\n'); }
            b'r' => { *index += 1; out.push(b'\r'); }
            b't' => { *index += 1; out.push(b'\t'); }
            b'x' | b'X' => {
                *index += 1;
                let decoded = bytes.get(*index..*index + 2).and_then(|pair| std::str::from_utf8(pair).ok()).and_then(|hex| u8::from_str_radix(hex, 16).ok());
                if let Some(hex) = decoded { *index += 2; out.push(hex); } else { out.push(esc); }
            }
            b'0'..=b'7' => {
                let (mut value, mut digits) = (0u32, 0);
                while digits < 3 {
                    let Some(&digit @ b'0'..=b'7') = bytes.get(*index) else { break };
                    value = value * 8 + u32::from(digit - b'0');
                    *index += 1;
                    digits += 1;
                }
                if let Ok(decoded) = u8::try_from(value) { out.push(decoded); }
            }
            _ => { *index += 1; out.push(esc); }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
static HEAD_READS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn resolve_head_transcript(path: &Path) -> Option<(PathBuf, Stamp)> {
    if let Some(stamp) = file_stamp(path) {
        return Some((path.to_path_buf(), stamp));
    }
    let fallback = path.with_file_name("transcript.jsonl");
    if fallback == path {
        return None;
    }
    file_stamp(&fallback).map(|stamp| (fallback, stamp))
}

fn read_transcript_head(path: &Path) -> Option<Option<HeadKind>> {
    #[cfg(test)]
    HEAD_READS.lock().unwrap_or_else(PoisonError::into_inner).push(path.to_path_buf());
    let file = File::open(path).ok()?;
    let mut saw_record = false;
    for line in BufReader::new(file.take(HEAD_READ_BYTES))
        .lines()
        .take(HEAD_READ_LINES)
        .map_while(Result::ok)
    {
        let Ok(record) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if !saw_record {
            saw_record = true;
            if record["type"] == "SYSTEM_MESSAGE" {
                return Some(Some(HeadKind::Subagent));
            }
        }
        if record["type"] == "USER_INPUT" {
            let first = record["content"]
                .as_str()
                .map(|content| tag_content(content, "USER_REQUEST").unwrap_or(content))
                .and_then(prompt_title);
            return Some(Some(HeadKind::Prompt(first)));
        }
    }
    Some(saw_record.then_some(HeadKind::Prompt(None)))
}

fn read_transcript_tail(path: &Path) -> TranscriptTail {
    let Some(tail) = read_tail(path) else {
        return TranscriptTail::default();
    };
    let reply = last_reply(&tail).map(|reply| reply_ending(&reply)).unwrap_or_default();
    let (context_tokens, context_model) = context_usage(&tail);
    TranscriptTail {
        last_message: reply.message,
        reply_marker: reply.marker,
        reply_asks: reply.asks,
        running_tool: running_tool(&tail),
        context_tokens,
        context_model,
    }
}

fn model_and_effort(name: &str) -> (String, Option<String>) {
    let effort = |level: &str| EFFORTS.contains(&level.to_ascii_lowercase().as_str()).then(|| level.to_ascii_lowercase());
    if let Some((model, level)) = name.strip_suffix(')').and_then(|rest| rest.rsplit_once(" (")) {
        if let Some(level) = effort(level) {
            return (model.trim().to_string(), Some(level));
        }
    }
    match name.rsplit_once('-') {
        Some((model, level)) if !name.contains(' ') => match effort(level) {
            Some(level) => (model.to_string(), Some(level)),
            None => (name.to_string(), None),
        },
        _ => (name.to_string(), None),
    }
}

fn records(tail: &str) -> impl Iterator<Item = Value> + '_ {
    tail.lines().rev().filter_map(|line| serde_json::from_str::<Value>(line).ok())
}

fn running_tool(tail: &str) -> Option<ToolCall> {
    for record in records(tail) {
        match record["type"].as_str() {
            Some("USER_INPUT") => return None,
            Some("PLANNER_RESPONSE") => {
                if let Some(call) = record["tool_calls"].as_array().and_then(|calls| calls.last()) {
                    return antigravity_tool_call(call);
                }
            }
            _ => {}
        }
    }
    None
}

fn context_usage(tail: &str) -> (Option<u64>, Option<String>) {
    for record in records(tail) {
        match record["type"].as_str() {
            Some("CHECKPOINT") => return (None, None),
            Some("PLANNER_RESPONSE") if record["input_tokens"].is_u64() => {
                let total: u64 = ["input_tokens", "cache_read_tokens"].iter().filter_map(|key| record[*key].as_u64()).sum();
                let tokens = (total > 0).then_some(total);
                return (tokens, tokens.and_then(|_| text(&record["model"])));
            }
            _ => {}
        }
    }
    (None, None)
}

fn last_reply(tail: &str) -> Option<String> {
    for record in records(tail) {
        match record["type"].as_str() {
            Some("USER_INPUT") => return None,
            Some("PLANNER_RESPONSE") if record["content"].as_str().is_some_and(|content| !content.trim().is_empty()) => {
                return text(&record["content"]);
            }
            _ => {}
        }
    }
    None
}

fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|text| !text.is_empty()).map(str::to_string)
}

pub(super) fn gemini_dir(home_dir: &Path) -> PathBuf {
    super::config_dirs::override_for(PROVIDER).unwrap_or_else(|| home_dir.join(".gemini"))
}

fn hooks_path(home_dir: &Path) -> PathBuf {
    gemini_dir(home_dir).join("config").join("hooks.json")
}

pub(super) fn prompt_files(home_dir: &Path) -> Vec<PathBuf> {
    if lives_here(home_dir) {
        vec![gemini_dir(home_dir).join("GEMINI.md")]
    } else {
        Vec::new()
    }
}

fn lives_here(home_dir: &Path) -> bool {
    let gemini = gemini_dir(home_dir);
    DATA_DIRS.iter().any(|dir| gemini.join(dir).is_dir())
}

fn hook_group(env: &HookEnv) -> Value {
    let handler = |command: String, timeout: i64| json!({ "type": "command", "command": command, "timeout": timeout });
    let running = |phase: &str| handler(agent_running_command_with(env.running_script, PROVIDER, phase), 5);
    json!({
        "enabled": true,
        "SessionStart": [running("start")],
        "PreInvocation": [running("running")],
        "PreToolUse": [{ "matcher": QUESTION_TOOL, "hooks": [running("ask")] }],
        "PostToolUse": [{ "matcher": QUESTION_TOOL, "hooks": [running("answered")] }],
        "Stop": [running("stop"), handler(agent_status_command(env.status_script, PROVIDER, "completed"), 10)],
    })
}

fn read_config(path: &Path) -> Option<Value> {
    fs::read_to_string(path).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok())
}

fn hooks_state(env: &HookEnv) -> HookInstallState {
    if !lives_here(env.home_dir) {
        return HookInstallState::Absent;
    }
    let state = match read_config(&hooks_path(env.home_dir)) {
        Some(config) if config[HOOK_NAME] == hook_group(env) => HookInstallState::Current,
        Some(config) if super::is_island_hook_text(&config.to_string()) => HookInstallState::Outdated,
        _ => HookInstallState::NotInstalled,
    };
    match (state, env.running_script.parent()) {
        (HookInstallState::Current, Some(app_dir))
            if antigravity_statusline::never_installed(&gemini_dir(env.home_dir), app_dir) =>
        {
            HookInstallState::Outdated
        }
        _ => state,
    }
}

pub(super) fn install_hooks(env: &HookEnv) -> Result<(), String> {
    if !lives_here(env.home_dir) {
        return Ok(());
    }
    let path = hooks_path(env.home_dir);
    let mut config = match fs::read_to_string(&path) {
        Ok(content) if !content.trim().is_empty() => serde_json::from_str::<Value>(&content)
            .map_err(|error| format!("Failed to parse Antigravity hooks.json: {error}"))?,
        _ => json!({}),
    };
    let root = config
        .as_object_mut()
        .ok_or_else(|| "Antigravity hooks.json must contain a JSON object.".to_string())?;
    root.insert(HOOK_NAME.to_string(), hook_group(env));
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|error| format!("Failed to create {}: {error}", dir.display()))?;
    }
    let content = serde_json::to_string_pretty(&config)
        .map_err(|error| format!("Failed to serialize Antigravity hooks.json: {error}"))?;
    write_text_file(&path, &content)?;
    match env.running_script.parent() {
        Some(app_dir) => antigravity_statusline::install(&gemini_dir(env.home_dir), app_dir),
        None => Ok(()),
    }
}

pub(super) fn uninstall_hooks(env: &HookEnv) -> Result<(), String> {
    if let Some(app_dir) = env.running_script.parent() {
        antigravity_statusline::uninstall(&gemini_dir(env.home_dir), app_dir)?;
    }
    let path = hooks_path(env.home_dir);
    let content = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("Failed to read Antigravity hooks.json: {error}")),
    };
    let trimmed = content.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let mut config: Value = serde_json::from_str(trimmed)
        .map_err(|error| format!("Failed to parse Antigravity hooks.json: {error}"))?;
    let root = config
        .as_object_mut()
        .ok_or_else(|| "Antigravity hooks.json must contain a JSON object.".to_string())?;
    if root.remove(HOOK_NAME).is_none() {
        return Ok(());
    }
    let serialized = serde_json::to_string_pretty(&config)
        .map_err(|error| format!("Failed to serialize Antigravity hooks.json: {error}"))?;
    write_text_file(&path, &serialized)
}

#[cfg(test)]
#[path = "antigravity_tests.rs"]
mod tests;

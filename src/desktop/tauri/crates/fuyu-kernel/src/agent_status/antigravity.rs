use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Instant, SystemTime},
};

use serde_json::Value;

#[path = "antigravity_cache.rs"]
mod cache;
use cache::{
    dir_mtime, file_stamp, CachedSessionItem, DirCheck, SessionCache, Stamp, TranscriptTail,
};
#[cfg(test)]
use cache::{CachedEntry, MAX_CACHED_DIRS, MAX_CACHED_FILES, SESSION_CACHE_TTL_MS};

use super::antigravity_plugin;
use super::antigravity_statusline::{self, StatuslineContext};
use super::context_window::{antigravity_percent, antigravity_window};
use super::harness::{Harness, Hooks, StatusLight};
use super::markers::AGENT_RUNNING_STALE_AFTER_MS;
use super::reply_text::reply_ending;
use super::session_scan::{pick_title, read_tail};
use super::sessions::{claude_model_label, expire_stale_background, parse_timestamp_ms, session_phase, AgentSessionSummary, TurnState};
use super::snapshot::system_time_to_unix_millis;
use super::title::{display_title, folder_title, prompt_title, tag_content};
use super::tool_call::{antigravity_tool_call, ToolCall};

pub const PROVIDER: &str = "antigravity";
const SAVED_DIR: &str = "agent-antigravity";
const DATA_DIRS: [&str; 3] = ["antigravity", "antigravity-ide", "antigravity-cli"];
pub const QUESTION_TOOL: &str = "ask_question";
const MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;
const HEAD_READ_BYTES: u64 = 512 * 1024;
const HEAD_READ_LINES: usize = 16;
const EFFORTS: [&str; 6] = ["minimal", "low", "medium", "high", "xhigh", "max"];

static SESSION_CACHE: Mutex<SessionCache> = Mutex::new(SessionCache::new());

pub const HARNESS: Harness = Harness {
    id: PROVIDER,
    hooks: Some(Hooks {
        install: antigravity_plugin::install_hooks,
        check: antigravity_plugin::hooks_state,
        uninstall: antigravity_plugin::uninstall_hooks,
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
    stamp: Stamp,
}

#[derive(Clone)]
struct HookInput {
    conversation_id: String,
    cwd: Option<String>,
    prompt: Option<String>,
    raw_model: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    brain_dir: Option<PathBuf>,
    transcript_path: Option<PathBuf>,
    tool: Option<ToolCall>,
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
    let raw_model = text(&input["modelName"]);
    let (model, effort) = raw_model.as_deref().map(model_and_effort).unzip();
    let brain_dir = text(&input["artifactDirectoryPath"])
        .as_deref()
        .and_then(brain_root)
        .or_else(|| text(&input["transcriptPath"]).as_deref().and_then(brain_root));
    let transcript_path = text(&input["transcriptPath"]).map(PathBuf::from);
    let tool = antigravity_tool_call(&input["toolCall"]);
    Some(HookInput { conversation_id, cwd, prompt, raw_model, model, effort: effort.flatten(), brain_dir, transcript_path, tool })
}

#[cfg(test)]
pub fn sessions(app_dir: &Path, now: i64, window_ms: i64) -> Vec<AgentSessionSummary> {
    sessions_at(app_dir, None, true, now, window_ms)
}

pub fn sessions_at(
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
    scan_sessions_at(cache, app_dir, home_dir, local, now, window_ms, Instant::now())
}

fn scan_sessions_at(
    cache: &mut SessionCache,
    app_dir: &Path,
    home_dir: Option<&Path>,
    local: bool,
    now: i64,
    window_ms: i64,
    at: Instant,
) -> Vec<AgentSessionSummary> {
    let saved_dir = app_dir.join(SAVED_DIR);
    let may_discard = super::may_change_hook_files();
    let dir_key = (app_dir.to_path_buf(), home_dir.map(Path::to_path_buf), local);
    let Some(saved_dir_mtime) = fs::metadata(&saved_dir).ok().filter(fs::Metadata::is_dir).map(|meta| meta.modified().ok()) else {
        if let Some(dirs) = &mut cache.dirs {
            dirs.remove(&dir_key);
        }
        cache.prune(&saved_dir, &HashSet::new(), now);
        return Vec::new();
    };
    let statusline_path = local.then(|| app_dir.join(antigravity_statusline::SNAPSHOT_FILE_NAME));
    let check = DirCheck {
        saved_dir: &saved_dir,
        saved_dir_mtime,
        statusline_path: statusline_path.as_deref(),
        may_discard,
        now,
        window_ms,
        at,
    };
    let mut existing = cache.dirs.as_mut().and_then(|dirs| dirs.remove(&dir_key));
    if let Some(mut entry) = existing.take() {
        if entry.can_reuse(&check) {
            entry.last_seen_ms = now;
            let seen_hooks = cache.touch_reused(&entry, now);
            let sessions = materialize_cached(&entry.items, now, window_ms);
            cache.dirs.get_or_insert_with(HashMap::new).insert(dir_key, entry);
            cache.prune(&saved_dir, &seen_hooks, now);
            return sessions;
        }
        existing = Some(entry);
    }

    let is_new_entry = existing.is_none();
    let mut dir_entry = existing.unwrap_or_default();
    if is_new_entry {
        let _ = dir_entry.take_watch_changed(&saved_dir, at);
    }
    #[cfg(test)]
    {
        cache.dir_reads += 1;
    }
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
        let Some(file_at) = system_time_to_unix_millis(modified) else { continue };
        if now - file_at > MAX_AGE_MS {
            discard(&path, &mut seen_hooks);
            continue;
        }
        let stamp = (meta.len(), Some(modified));
        seen_hooks.insert(path.clone());
        let Some(input) = cache.hook_input(&path, stamp, now) else { continue };
        let id = input.conversation_id.clone();
        match newest.get(&id) {
            Some(known) if known.at > file_at => discard(&path, &mut seen_hooks),
            _ => {
                if let Some(older) = newest.insert(id, Saved { at: file_at, state, input, path, stamp }) {
                    discard(&older.path, &mut seen_hooks);
                }
            }
        }
    }
    let (statusline, statusline_stamp) = if local {
        cache.statusline(app_dir, now)
    } else {
        (None, None)
    };
    let mut annotation_dir_set: Vec<PathBuf> = Vec::new();
    if let Some(home) = home_dir {
        let gemini = if local { gemini_dir(home) } else { home.join(".gemini") };
        for name in DATA_DIRS {
            let dir = gemini.join(name).join("annotations");
            if !annotation_dir_set.contains(&dir) {
                annotation_dir_set.push(dir);
            }
        }
    }
    for saved in newest.values() {
        if local {
            if let Some(dir) = &saved.input.brain_dir {
                let candidate = dir.join("annotations");
                if !annotation_dir_set.contains(&candidate) {
                    annotation_dir_set.push(candidate);
                }
            }
        }
    }
    let annotation_dirs: Vec<(PathBuf, Option<SystemTime>)> = annotation_dir_set
        .iter()
        .map(|dir| (dir.clone(), dir_mtime(dir)))
        .collect();
    let existing_annotation_dirs: HashSet<PathBuf> = annotation_dirs
        .iter()
        .filter(|(_, mtime)| mtime.is_some())
        .map(|(dir, _)| dir.clone())
        .collect();

    let ctx = BuildContext {
        home_dir,
        local,
        existing_annotation_dirs: &existing_annotation_dirs,
        statusline: statusline.as_ref(),
        now,
    };
    let mut items = Vec::new();
    for (id, saved) in newest {
        if now - saved.at > window_ms {
            continue;
        }
        items.push(build_cached_item(cache, id, &saved, &ctx));
    }
    let sessions = materialize_cached(&items, now, window_ms);
    dir_entry.saved_dir_mtime = saved_dir_mtime;
    dir_entry.annotation_dirs = annotation_dirs;
    dir_entry.statusline_stamp = statusline_stamp;
    dir_entry.window_ms = window_ms;
    dir_entry.may_discard = may_discard;
    dir_entry.listed_at = Some(at);
    dir_entry.last_seen_ms = now;
    dir_entry.seen_hooks = seen_hooks.iter().cloned().collect();
    dir_entry.items = items;
    cache.dirs.get_or_insert_with(HashMap::new).insert(dir_key, dir_entry);
    cache.prune(&saved_dir, &seen_hooks, now);
    sessions
}

fn materialize_cached(items: &[CachedSessionItem], now: i64, window_ms: i64) -> Vec<AgentSessionSummary> {
    items
        .iter()
        .filter(|item| now - item.at <= window_ms)
        .filter_map(|item| {
            let mut summary = item.summary.clone()?;
            summary.phase = session_phase(item.state, now - item.at, AGENT_RUNNING_STALE_AFTER_MS);
            expire_stale_background(&mut summary, now, AGENT_RUNNING_STALE_AFTER_MS);
            Some(summary)
        })
        .collect()
}

struct BuildContext<'a> {
    home_dir: Option<&'a Path>,
    local: bool,
    existing_annotation_dirs: &'a HashSet<PathBuf>,
    statusline: Option<&'a StatuslineContext>,
    now: i64,
}

fn build_cached_item(
    cache: &mut SessionCache,
    session_id: String,
    saved: &Saved,
    ctx: &BuildContext<'_>,
) -> CachedSessionItem {
    let input = &saved.input;
    let (annotation, annotation_path, annotation_stamp) = read_annotation(
        cache,
        input,
        &session_id,
        ctx.home_dir,
        ctx.local,
        ctx.existing_annotation_dirs,
        ctx.now,
    );
    let transcript = resolve_transcript_path(input, &session_id, ctx.home_dir, ctx.local);
    if annotation.archived || is_headless_cli(input, &annotation) {
        return CachedSessionItem {
            at: saved.at,
            state: saved.state,
            hook_path: saved.path.clone(),
            hook_stamp: saved.stamp,
            annotation_path,
            annotation_stamp,
            transcript_path: transcript.clone(),
            transcript_stamp: transcript.as_deref().and_then(file_stamp),
            summary: None,
        };
    }
    let first_prompt = if annotation.title.is_some() {
        None
    } else {
        match transcript.as_deref().and_then(|path| cache.transcript_head(path, ctx.now)) {
            Some(HeadKind::Subagent) => {
                return CachedSessionItem {
                    at: saved.at,
                    state: saved.state,
                    hook_path: saved.path.clone(),
                    hook_stamp: saved.stamp,
                    annotation_path,
                    annotation_stamp,
                    transcript_path: transcript.clone(),
                    transcript_stamp: transcript.as_deref().and_then(file_stamp),
                    summary: None,
                };
            }
            Some(HeadKind::Prompt(first)) => first,
            None => input.prompt.clone(),
        }
    };
    let (title, title_source) = pick_title(None, annotation.title, first_prompt, input.cwd.as_deref().and_then(folder_title));
    let (tail, transcript_stamp) = match transcript.as_deref().and_then(|path| cache.transcript_tail(path, ctx.now)) {
        Some((tail, stamp)) => (tail, Some(stamp)),
        None => (TranscriptTail::default(), None),
    };
    let matched = ctx.statusline.filter(|snap| snap.session_id == session_id);
    let context_tokens = tail.context_tokens.or_else(|| matched.and_then(|snap| snap.current_tokens));
    let context_window = matched
        .map(|snap| snap.window_size)
        .or_else(|| tail.context_model.as_deref().or(input.raw_model.as_deref()).and_then(antigravity_window));
    let context_percent = context_tokens.zip(context_window).and_then(|(tokens, window)| antigravity_percent(tokens, window));
    let summary = AgentSessionSummary {
        provider: PROVIDER,
        session_id,
        cwd: input.cwd.clone(),
        title,
        title_source,
        model: input.model.clone(),
        effort: input.effort.clone(),
        phase: "completed",
        last_message: tail.last_message,
        reply_marker: tail.reply_marker,
        reply_asks: tail.reply_asks,
        updated_at: saved.at,
        host: None,
        turn_started_at: tail.turn_started_at,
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
        context_tokens, context_percent, failure_reason: None,
    };
    CachedSessionItem {
        at: saved.at,
        state: saved.state,
        hook_path: saved.path.clone(),
        hook_stamp: saved.stamp,
        annotation_path,
        annotation_stamp,
        transcript_path: transcript,
        transcript_stamp,
        summary: Some(summary),
    }
}

#[derive(Clone, Default)]
struct Annotation {
    present: bool,
    title: Option<String>,
    archived: bool,
}

fn is_headless_cli(input: &HookInput, annotation: &Annotation) -> bool {
    if input.cwd.is_some() || annotation.present {
        return false;
    }
    let from_cli = |path: &Path| path.components().any(|component| component.as_os_str() == "antigravity-cli");
    input.brain_dir.as_deref().is_some_and(from_cli) || input.transcript_path.as_deref().is_some_and(from_cli)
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
    existing_annotation_dirs: &HashSet<PathBuf>,
    now: i64,
) -> (Annotation, Option<PathBuf>, Option<Stamp>) {
    if !valid_session_id(session_id) {
        return (Annotation::default(), None, None);
    }
    let file_name = format!("{session_id}.pbtxt");
    let mut dirs = Vec::new();
    if local {
        if let Some(dir) = &input.brain_dir {
            dirs.push(dir.join("annotations"));
        }
    }
    if let Some(home) = home_dir {
        let gemini = if local { gemini_dir(home) } else { home.join(".gemini") };
        for name in DATA_DIRS {
            let dir = gemini.join(name).join("annotations");
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    for dir in dirs {
        if !existing_annotation_dirs.contains(&dir) {
            continue;
        }
        let path = dir.join(&file_name);
        if let Some((annotation, stamp)) = cache.annotation(&path, now) {
            return (annotation, Some(path), Some(stamp));
        }
    }
    (Annotation::default(), None, None)
}

fn parse_annotation(text: &str) -> Annotation {
    let bytes = text.as_bytes();
    let mut out = Annotation { present: true, ..Annotation::default() };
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
        turn_started_at: last_turn_started_at(&tail),
        context_tokens,
        context_model,
    }
}

fn last_turn_started_at(tail: &str) -> Option<i64> {
    records(tail)
        .find(|record| record["type"] == "USER_INPUT")
        .and_then(|record| record["created_at"].as_str().and_then(parse_timestamp_ms))
}

fn model_and_effort(name: &str) -> (String, Option<String>) {
    let effort = |level: &str| EFFORTS.contains(&level.to_ascii_lowercase().as_str()).then(|| level.to_ascii_lowercase());
    let (base, level) = if let Some((model, level)) = name.strip_suffix(')').and_then(|rest| rest.rsplit_once(" (")) {
        if let Some(level) = effort(level) {
            (model.trim(), Some(level))
        } else {
            (name, None)
        }
    } else if !name.contains(' ') {
        match name.rsplit_once('-') {
            Some((model, level)) => match effort(level) {
                Some(level) => (model, Some(level)),
                None => (name, None),
            },
            None => (name, None),
        }
    } else {
        (name, None)
    };
    (format_model_name(base), level)
}

fn format_model_name(name: &str) -> String {
    if name.contains(' ') {
        return name.to_string();
    }
    let bare = name.rsplit('/').next().unwrap_or(name);
    if bare.contains("claude-") {
        return claude_model_label(bare);
    }
    let lower = bare.to_ascii_lowercase();
    if lower.starts_with("gemini-") {
        return lower
            .split('-')
            .filter(|part| !part.is_empty())
            .map(title_token)
            .collect::<Vec<_>>()
            .join(" ");
    }
    name.to_string()
}

fn title_token(token: &str) -> String {
    let mut chars = token.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() => first.to_ascii_uppercase().to_string() + chars.as_str(),
        _ => token.to_string(),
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

pub fn gemini_dir(home_dir: &Path) -> PathBuf {
    super::config_dirs::override_for(PROVIDER).unwrap_or_else(|| home_dir.join(".gemini"))
}

pub fn prompt_files(home_dir: &Path) -> Vec<PathBuf> {
    if lives_here(home_dir) {
        vec![antigravity_plugin::rules_path(&gemini_dir(home_dir))]
    } else {
        Vec::new()
    }
}

pub fn legacy_prompt_files(home_dir: &Path) -> Vec<PathBuf> {
    vec![gemini_dir(home_dir).join("GEMINI.md")]
}

pub fn prepare_prompt_dir(home_dir: &Path) -> Result<(), String> {
    if lives_here(home_dir) {
        antigravity_plugin::prepare(&gemini_dir(home_dir))
    } else {
        Ok(())
    }
}

pub fn prune_plugin(home_dir: &Path) -> Result<(), String> {
    antigravity_plugin::prune(&gemini_dir(home_dir))
}

pub fn lives_here(home_dir: &Path) -> bool {
    let gemini = gemini_dir(home_dir);
    DATA_DIRS.iter().any(|dir| gemini.join(dir).is_dir())
}

#[cfg(test)]
#[path = "antigravity_tests.rs"]
mod tests;

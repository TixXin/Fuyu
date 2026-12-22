use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant, SystemTime},
};

use serde_json::Value;

use super::harness::{Harness, Hooks, RemoteFiles, ScanRoots, StatusLight};
use super::markers::AGENT_RUNNING_STALE_AFTER_MS;
use super::session_scan::pick_title;
use super::reply_text::reply_ending;
use super::sessions::{session_phase, AgentSessionSummary, TurnState};
use super::snapshot::system_time_to_unix_millis;
use super::title::{display_title, folder_title, prompt_title};
use super::todo_list::{todo_items, unfinished};
use super::tool_call::ToolCall;
use super::window_focus::app_name;
use fuyu_platform::platform::{self, tree_watch::TreeWatch};

pub const PROVIDER: &str = "dsh";
const EXES: [&str; 6] = [
    "DeepSeek Harness.exe",
    "DSH Desktop.exe",
    "dsh-desktop.exe",
    "DSH Desktop Beta.exe",
    "DSH NEXT.exe",
    "dsh-desktop-next.exe",
];
const LOGS: [&str; 2] = ["session.v3.jsonl.zstd", "session.v4.jsonl.zstd"];
const MAX_CHECKPOINT_BYTES: u64 = 512 * 1024;
const MAX_CACHED: usize = 256;
const MAX_CACHED_ROOTS: usize = 8;
const FULL_RESCAN: Duration = Duration::from_secs(10);

type Parsed = Option<(AgentSessionSummary, TurnState)>;
type Stamp = (u64, Option<SystemTime>);

struct CachedFile {
    id: String,
    stamp: Stamp,
    at: i64,
    parsed: Parsed,
    log_path: Option<PathBuf>,
    log_checked_at: Option<Option<SystemTime>>,
}

#[derive(Default)]
struct RootCache {
    watch: Option<TreeWatch>,
    watch_tried_at: Option<Instant>,
    dir_mtime: Option<SystemTime>,
    window_ms: i64,
    listed_at: Option<Instant>,
    last_used_ms: i64,
    files: HashMap<PathBuf, CachedFile>,
}

impl RootCache {
    fn clear(&mut self) {
        self.watch = None;
        self.dir_mtime = None;
        self.listed_at = None;
        self.files.clear();
    }

    fn take_watch_changed(&mut self, dir: &Path, at: Instant) -> bool {
        match self.watch.as_mut().map(TreeWatch::take_changed) {
            Some(Some(changed)) => return changed,
            Some(None) => self.watch = None,
            None => {}
        }
        if self.watch_tried_at.is_none_or(|tried| at.saturating_duration_since(tried) >= FULL_RESCAN) {
            self.watch_tried_at = Some(at);
            self.watch = TreeWatch::new(dir);
            return self.listed_at.is_none();
        }
        false
    }

    fn prune(&mut self, now: i64, retain_window_ms: i64) {
        self.files.retain(|_, item| now - item.at <= retain_window_ms);
        if self.files.len() > MAX_CACHED {
            let mut order: Vec<(PathBuf, i64)> = self.files.iter().map(|(path, item)| (path.clone(), item.at)).collect();
            order.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(&right.0)));
            for (path, _) in order.into_iter().take(self.files.len() - MAX_CACHED) {
                self.files.remove(&path);
            }
        }
    }
}

#[derive(Default)]
struct DshCache {
    roots: HashMap<PathBuf, RootCache>,
    #[cfg(test)]
    dir_reads: usize,
}

impl DshCache {
    fn prune_roots(&mut self) {
        if self.roots.len() <= MAX_CACHED_ROOTS {
            return;
        }
        let mut order: Vec<(PathBuf, i64)> = self
            .roots
            .iter()
            .map(|(root, entry)| (root.clone(), entry.last_used_ms))
            .collect();
        order.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(&right.0)));
        for (root, _) in order.into_iter().take(self.roots.len() - MAX_CACHED_ROOTS) {
            self.roots.remove(&root);
        }
    }

    #[cfg(test)]
    fn cached_file_count(&self, root: &Path) -> usize {
        self.roots.get(root).map_or(0, |entry| entry.files.len())
    }
}

static DIR_CACHE: Mutex<Option<DshCache>> = Mutex::new(None);

const HOME_VARIABLES: [&str; 2] = ["DSH_HOME", "DSH_DESKTOP_NEXT_HOME"];
const CHOSEN_HOMES: [(&str, &str, &str); 5] = [
    ("DSH NEXT/home", "desktop-next-location.json", "home"),
    ("DSH NEXT/home", "desktop-next-last-home.json", "home"),
    ("DSH Desktop Beta/home", "desktop-next-location.json", "home"),
    ("DSH Desktop Beta/home", "desktop-next-last-home.json", "home"),
    ("DSH Desktop/data-directory", "state.json", "activeHome"),
];
const MAX_POINTER_BYTES: u64 = 64 * 1024;
const MIRRORED_HOMES: [&str; 3] = [".dsh", ".dsh-beta", ".dsh-home"];

pub const HARNESS: Harness = Harness {
    id: PROVIDER,
    hooks: Some(Hooks {
        install: super::dsh_hooks::install_hooks,
        check: super::dsh_hooks::hooks_state,
        uninstall: super::dsh_hooks::uninstall_hooks,
    }),
    status_light: Some(StatusLight {
        running_marker: "agent-dsh-running.flag",
        running_hold: "agent-dsh-running-hold.flag",
        saved_inputs: &[],
    }),
    sessions: Some(read_sessions),
    remote: Some(RemoteFiles {
        find: &[
            "dshc() { find \"$1/storages/session_projcache/sessions\" -maxdepth 1 -type f -name '*.json' -mmin -\"$W\" 2>/dev/null | while IFS= read -r f; do i=${f##*/}; i=${i%.json}; for l in \"$1\"/sessions/*/\"$i\"/session.v[34].jsonl.zstd; do [ -f \"$l\" ] && { printf '%s\\t%s\\n' \"$f\" \"$2/storages/session_projcache/sessions/${f##*/}\"; break; }; done; done; }",
            "dshc .dsh .dsh",
            "dshc .dsh-beta .dsh-beta",
            "case \"$DSH_HOME\" in /*) [ \"$DSH_HOME\" = \"$HOME/.dsh\" ] || [ \"$DSH_HOME\" = \"$HOME/.dsh-beta\" ] || dshc \"$DSH_HOME\" .dsh-home ;; esac",
        ],
        session_dirs: &[],
        files: &[],
        checkpoint_dirs: &[
            ".dsh/storages/session_projcache/sessions/",
            ".dsh-beta/storages/session_projcache/sessions/",
            ".dsh-home/storages/session_projcache/sessions/",
        ],
    }),
};

fn read_sessions(roots: &ScanRoots, now: i64, window_ms: i64) -> Vec<AgentSessionSummary> {
    if roots.local_app_dir.is_some() {
        return sessions(roots.home_dir, now, window_ms);
    }
    let mirrored = MIRRORED_HOMES.iter().map(|home| roots.home_dir.join(home)).collect();
    sessions_in(mirrored, now, window_ms, false)
}

fn app_data(home_dir: &Path) -> PathBuf {
    if cfg!(windows) {
        home_dir.join("AppData").join("Roaming")
    } else if cfg!(target_os = "macos") {
        home_dir.join("Library").join("Application Support")
    } else {
        home_dir.join(".config")
    }
}

fn expand_home(value: &OsStr, home_dir: &Path) -> Option<PathBuf> {
    let text = value.to_string_lossy();
    let text = text.trim();
    let path = if text == "~" {
        home_dir.to_path_buf()
    } else if let Some(rest) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")) {
        home_dir.join(rest)
    } else {
        PathBuf::from(text)
    };
    (!text.is_empty() && path.is_absolute()).then_some(path)
}

fn chosen_home(app_data: &Path, (dir, file, key): (&str, &str, &str)) -> Option<PathBuf> {
    let path = dir.split('/').fold(app_data.to_path_buf(), |path, part| path.join(part)).join(file);
    let bytes = fs::read(&path).ok().filter(|bytes| bytes.len() as u64 <= MAX_POINTER_BYTES)?;
    let value = serde_json::from_slice::<Value>(&bytes).ok()?;
    let home = PathBuf::from(value[key].as_str()?);
    home.is_absolute().then_some(home)
}

fn roots(home_dir: &Path, var: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let app_data = app_data(home_dir);
    let mut roots: Vec<PathBuf> = Vec::new();
    let candidates = HOME_VARIABLES
        .iter()
        .filter_map(|name| var(name).and_then(|value| expand_home(&value, home_dir)))
        .chain([
            home_dir.join(".dsh"),
            home_dir.join(".dsh-beta"),
            home_dir.join("AppData").join("Roaming").join("dsh-desktop").join("harness"),
            app_data.join("dshed").join("dsh"),
        ])
        .chain(CHOSEN_HOMES.into_iter().filter_map(|pointer| chosen_home(&app_data, pointer)));
    for root in candidates {
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

pub fn prompt_files(home_dir: &Path) -> Vec<PathBuf> {
    homes(home_dir).into_iter().map(|home| home.join("AGENTS.md")).collect()
}

pub fn homes(home_dir: &Path) -> Vec<PathBuf> {
    if let Some(custom) = super::config_dirs::override_for(PROVIDER) {
        return vec![custom];
    }
    roots(home_dir, super::config_dirs::process_env)
}

pub fn sessions(home_dir: &Path, now: i64, window_ms: i64) -> Vec<AgentSessionSummary> {
    sessions_in(homes(home_dir), now, window_ms, true)
}

fn sessions_in(roots: Vec<PathBuf>, now: i64, window_ms: i64, check_logs: bool) -> Vec<AgentSessionSummary> {
    let mut cache = DIR_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    let cache = cache.get_or_insert_with(DshCache::default);
    sessions_in_cache(cache, roots, now, window_ms, check_logs, Instant::now())
}

fn sessions_in_cache(
    cache: &mut DshCache,
    roots: Vec<PathBuf>,
    now: i64,
    window_ms: i64,
    check_logs: bool,
    at: Instant,
) -> Vec<AgentSessionSummary> {
    let mut newest: HashMap<String, (AgentSessionSummary, TurnState)> = HashMap::new();
    for root in roots {
        let dir = root.join("storages").join("session_projcache").join("sessions");
        let Some(dir_meta) = fs::metadata(&dir).ok().filter(fs::Metadata::is_dir) else {
            if let Some(existing) = cache.roots.get_mut(&root) {
                existing.clear();
            }
            continue;
        };
        let current_dir_mtime = dir_meta.modified().ok();
        let entry = cache.roots.entry(root.clone()).or_default();
        entry.last_used_ms = now;
        let watch_changed = entry.take_watch_changed(&dir, at);
        let due = entry.listed_at.is_none_or(|listed| at.saturating_duration_since(listed) >= FULL_RESCAN);
        let widened = window_ms > entry.window_ms;
        let dir_changed = watch_changed || entry.dir_mtime != current_dir_mtime;
        let need_full_scan = due || widened || dir_changed;

        if need_full_scan {
            #[cfg(test)]
            {
                cache.dir_reads += 1;
            }
            let mut previous = std::mem::take(&mut entry.files);
            let mut next = HashMap::new();
            for item in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = item.path();
                let Some(id) = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .filter(|_| path.extension().is_some_and(|extension| extension == "json"))
                    .map(str::to_string)
                else {
                    continue;
                };
                let Ok(meta) = item.metadata() else {
                    continue;
                };
                let modified = meta.modified().ok();
                let Some(file_at) = modified.and_then(system_time_to_unix_millis) else {
                    continue;
                };
                if now - file_at > window_ms {
                    continue;
                }
                let stamp = (meta.len(), modified);
                let cached = match previous.remove(&path) {
                    Some(mut old) if old.stamp == stamp => {
                        old.at = file_at;
                        old
                    }
                    Some(old) => CachedFile {
                        parsed: read_checkpoint(&path, meta.len(), &id, file_at),
                        id,
                        stamp,
                        at: file_at,
                        log_path: old.log_path,
                        log_checked_at: old.log_checked_at,
                    },
                    None => CachedFile {
                        parsed: read_checkpoint(&path, meta.len(), &id, file_at),
                        id,
                        stamp,
                        at: file_at,
                        log_path: None,
                        log_checked_at: None,
                    },
                };
                next.insert(path, cached);
            }
            entry.files = next;
            entry.dir_mtime = current_dir_mtime;
            entry.window_ms = window_ms;
            entry.listed_at = Some(at);
            entry.prune(now, window_ms);
        } else {
            let retain_window = entry.window_ms.max(window_ms);
            entry.files.retain(|path, cached| {
                let Ok(meta) = fs::metadata(path) else {
                    return false;
                };
                let modified = meta.modified().ok();
                let Some(file_at) = modified.and_then(system_time_to_unix_millis) else {
                    return false;
                };
                if now - file_at > retain_window {
                    return false;
                }
                let stamp = (meta.len(), modified);
                if stamp != cached.stamp {
                    cached.stamp = stamp;
                    cached.at = file_at;
                    cached.parsed = read_checkpoint(path, meta.len(), &cached.id, file_at);
                }
                true
            });
            entry.prune(now, retain_window);
        }

        let logs_dir_mtime = check_logs
            .then(|| fs::metadata(root.join("sessions")).ok().and_then(|meta| meta.modified().ok()))
            .flatten();
        let mut shards: Option<Vec<PathBuf>> = None;
        for cached in entry.files.values_mut() {
            if now - cached.at > window_ms {
                continue;
            }
            if newest.get(&cached.id).is_some_and(|(known, _)| known.updated_at >= cached.at) {
                continue;
            }
            if check_logs && !ensure_log(cached, &root, logs_dir_mtime, &mut shards, need_full_scan) {
                continue;
            }
            if let Some(parsed) = cached.parsed.clone() {
                newest.insert(cached.id.clone(), parsed);
            }
        }
    }
    cache.prune_roots();
    newest
        .into_values()
        .map(|(mut summary, state)| {
            summary.phase = session_phase(state, now - summary.updated_at, AGENT_RUNNING_STALE_AFTER_MS);
            summary
        })
        .collect()
}

pub fn running_app() -> Option<String> {
    platform::process::running_executable(&EXES).map(|exe| app_name(&exe))
}

fn find_log_in_shards(shards: &[PathBuf], id: &str) -> Option<PathBuf> {
    for shard in shards {
        let session_dir = shard.join(id);
        for log in LOGS {
            let candidate = session_dir.join(log);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn ensure_log(
    cached: &mut CachedFile,
    root: &Path,
    logs_dir_mtime: Option<SystemTime>,
    shards: &mut Option<Vec<PathBuf>>,
    force_recheck: bool,
) -> bool {
    if let Some(path) = &cached.log_path {
        if path.is_file() {
            return true;
        }
        cached.log_path = None;
    }
    if !force_recheck && cached.log_checked_at == Some(logs_dir_mtime) {
        return false;
    }
    let list = shards.get_or_insert_with(|| {
        fs::read_dir(root.join("sessions"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .collect()
    });
    cached.log_path = find_log_in_shards(list, &cached.id);
    cached.log_checked_at = Some(logs_dir_mtime);
    cached.log_path.is_some()
}

fn read_checkpoint(path: &Path, len: u64, id: &str, at: i64) -> Parsed {
    (len <= MAX_CHECKPOINT_BYTES)
        .then(|| fs::read(path).ok())
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|value| parse_checkpoint(&value, id, at))
}

fn row<'a>(rows: &'a Value, key: &str, versions: &[u64]) -> Option<&'a Value> {
    let row = &rows[key];
    row["ver"].as_u64().is_some_and(|version| versions.contains(&version)).then_some(&row["val"])
}

fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|text| !text.trim().is_empty()).map(|text| text.trim().to_string())
}

fn parse_checkpoint(value: &Value, id: &str, at: i64) -> Parsed {
    if !matches!(value["version"].as_u64(), Some(3..=7)) {
        return None;
    }
    let record = &value["record"];
    if !matches!(record["identity"]["formatVersion"].as_u64(), Some(3 | 4)) {
        return None;
    }
    let rows = &record["rows"];
    let metadata = row(rows, "sessionListMetadata", &[1])?;
    if metadata["blank"].as_bool() != Some(false) {
        return None;
    }
    let in_turn = row(rows, "turnBoundary", &[2])?["openTurnStartSeq"].as_u64().is_some();
    let asking = row(rows, "userQuestions", &[2])
        .and_then(|questions| questions["questions"]["active"].as_array())
        .is_some_and(|active| active.iter().any(|question| question["state"] == "open"));
    let state = if asking {
        TurnState::AwaitingUser
    } else if in_turn {
        TurnState::Working
    } else {
        TurnState::Done
    };
    let cwd = text(&record["identity"]["cwd"]);
    let turn = row(rows, "turnOutline", &[2]).and_then(|outline| outline["turns"].as_array()?.last());
    let first_prompt = row(rows, "titleInput", &[1]).and_then(|input| input["first"]["text"].as_str()).and_then(prompt_title);
    let agent_title = row(rows, "title", &[1]).and_then(Value::as_str).and_then(display_title);
    let (title, title_source) = pick_title(None, agent_title, first_prompt, cwd.as_deref().and_then(folder_title));
    let model = row(rows, "modelSelection", &[2, 3]).map(|selection| &selection["lastUsed"]);
    let reply = turn.and_then(|turn| turn["response"].as_str()).map(reply_ending).unwrap_or_default();
    let summary = AgentSessionSummary {
        provider: PROVIDER,
        session_id: id.to_string(),
        cwd,
        title,
        title_source,
        model: model.and_then(|model| text(&model["model"])),
        effort: model.and_then(|model| text(&model["reasoningEffort"])),
        phase: "completed",
        last_message: reply.message,
        reply_marker: reply.marker,
        reply_asks: reply.asks,
        updated_at: at,
        host: None,
        turn_started_at: metadata["lastPromptAt"].as_i64(),
        last_prompt: turn.and_then(|turn| turn["prompt"].as_str()).and_then(prompt_title),
        current_tool: in_turn.then(|| current_tool(rows)).flatten(),
        permission_mode: permission_mode(rows),
        subagents: 0,
        background_tasks: 0,
        compacting: false,
        todos: row(rows, "todos", &[2]).and_then(|todos| unfinished(todo_items(todos))),
        closed: false,
        remote_host: None,
        parent_id: None,
        context_tokens: row(rows, "contextPressure", &[4, 5]).and_then(|pressure| pressure["surfaceTokens"].as_u64()),
        context_percent: None,
        failure_reason: None,
    };
    Some((summary, state))
}

fn current_tool(rows: &Value) -> Option<ToolCall> {
    let calls = rows["contextTimeline"]["val"]["callNames"].as_object()?;
    let (_, call) = calls.iter().filter(|(_, call)| call["name"].is_string()).max_by_key(|(_, call)| call["start"].as_i64())?;
    Some(ToolCall { name: text(&call["name"])?, detail: None })
}

fn permission_mode(rows: &Value) -> Option<&'static str> {
    if row(rows, "plan", &[3, 4]).is_some_and(|plan| plan["active"] == true) {
        return Some("plan");
    }
    let permissions = row(rows, "permissions", &[2]).filter(|permissions| permissions.is_object());
    let preset = permissions.and_then(|permissions| permissions["preset"].as_str());
    let sandbox = permissions
        .and_then(|permissions| permissions["sandbox"].as_str())
        .or_else(|| row(rows, "sandboxMode", &[1]).and_then(Value::as_str));
    let approval = permissions
        .and_then(|permissions| permissions["approval"].as_str())
        .or_else(|| row(rows, "approvalState", &[1]).and_then(|state| state["policy"].as_str()));
    if preset.is_none() && sandbox.is_none() && approval.is_none() {
        return None;
    }
    Some(match (preset, sandbox, approval) {
        (Some("auto"), _, _) => "auto",
        (Some("danger-full-access"), _, _) | (_, Some("danger-full-access"), Some("never")) => "bypass",
        (_, _, Some("never")) => "auto",
        _ => "default",
    })
}

#[cfg(test)]
#[path = "dsh_tests.rs"]
mod tests;

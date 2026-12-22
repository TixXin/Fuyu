use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant, SystemTime},
};

use serde_json::Value;

use super::session_scan::{TITLE_FROM_AGENT, TITLE_FROM_RENAME};
use super::sessions::AgentSessionSummary;
use super::snapshot::system_time_to_unix_millis;
use super::title::display_title;

const SESSIONS_DIR: &str = "claude-code-sessions";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesktopSession {
    pub cli_session_id: String,
    pub title: Option<String>,
    pub user_titled: bool,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub local_id: Option<String>,
    pub spawned_from: Option<String>,
    pub parent_id: Option<String>,
}

const ROOTS_TTL: Duration = Duration::from_secs(30);
const MAX_CACHED_HOMES: usize = 16;

type StoreMtimes = [Option<SystemTime>; 2];
type DesktopCache = HashMap<PathBuf, (SystemTime, Option<DesktopSession>)>;

struct CachedRoots {
    checked_at: Instant,
    store_mtimes: StoreMtimes,
    roots: Vec<PathBuf>,
}

static CACHE: Mutex<Option<DesktopCache>> = Mutex::new(None);
static ROOTS: Mutex<Option<HashMap<PathBuf, CachedRoots>>> = Mutex::new(None);

pub fn app_dir(home_dir: &Path) -> PathBuf {
    let base = if cfg!(target_os = "macos") {
        home_dir.join("Library").join("Application Support")
    } else if cfg!(windows) {
        home_dir.join("AppData").join("Roaming")
    } else {
        home_dir.join(".config")
    };
    base.join("Claude")
}

fn store_parents(home_dir: &Path) -> [PathBuf; 2] {
    let local = home_dir.join("AppData").join("Local");
    [local.join("Claude-Data"), local.join("Packages")]
}

fn store_mtimes(home_dir: &Path) -> StoreMtimes {
    if cfg!(any(windows, test, feature = "test-support")) {
        store_parents(home_dir).map(|dir| fs::metadata(dir).ok().and_then(|meta| meta.modified().ok()))
    } else {
        [None, None]
    }
}

fn store_packages(parent: &Path) -> Vec<PathBuf> {
    fs::read_dir(parent)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.file_name().is_some_and(|name| name.to_string_lossy().to_ascii_lowercase().starts_with("claude_")))
        .collect()
}

pub fn app_dirs(home_dir: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![app_dir(home_dir)];
    if cfg!(any(windows, test, feature = "test-support")) {
        let [moved, packages] = store_parents(home_dir);
        dirs.extend(store_packages(&packages).into_iter().map(|package| package.join("LocalCache").join("Roaming").join("Claude")));
        dirs.extend(store_packages(&moved));
    }
    dirs
}

fn scan_session_roots(home_dir: &Path) -> Vec<PathBuf> {
    app_dirs(home_dir).into_iter().map(|dir| dir.join(SESSIONS_DIR)).collect()
}

fn session_roots(home_dir: &Path) -> Vec<PathBuf> {
    let now = Instant::now();
    let mtimes = store_mtimes(home_dir);
    let mut guard = ROOTS.lock().unwrap_or_else(PoisonError::into_inner);
    let map = guard.get_or_insert_with(HashMap::new);
    if let Some(cached) = map.get(home_dir) {
        if cached.store_mtimes == mtimes && now.saturating_duration_since(cached.checked_at) < ROOTS_TTL {
            return cached.roots.clone();
        }
    }
    let roots = scan_session_roots(home_dir);
    if !map.contains_key(home_dir) && map.len() >= MAX_CACHED_HOMES {
        map.clear();
    }
    map.insert(home_dir.to_path_buf(), CachedRoots { checked_at: now, store_mtimes: mtimes, roots: roots.clone() });
    roots
}

pub fn sessions(home_dir: &Path, since: i64) -> HashMap<String, DesktopSession> {
    let mut found = HashMap::new();
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    let cache = cache.get_or_insert_with(HashMap::new);
    for (path, modified) in session_roots(home_dir).iter().flat_map(|root| session_files(root)) {
        if system_time_to_unix_millis(modified).is_none_or(|at| at < since) {
            continue;
        }
        let session = match cache.get(&path) {
            Some((known, session)) if *known == modified => session.clone(),
            _ => {
                let session = fs::read_to_string(&path).ok().and_then(|text| parse(&text));
                cache.insert(path.clone(), (modified, session.clone()));
                session
            }
        };
        if let Some(session) = session {
            found.insert(session.cli_session_id.clone(), session);
        }
    }
    cache.retain(|path, _| path.is_file());
    link_parents(&mut found);
    found
}

fn link_parents(found: &mut HashMap<String, DesktopSession>) {
    let by_local: HashMap<String, String> = found
        .values()
        .filter_map(|session| Some((session.local_id.clone()?, session.cli_session_id.clone())))
        .collect();
    for session in found.values_mut() {
        session.parent_id = session
            .spawned_from
            .as_ref()
            .and_then(|parent| by_local.get(parent))
            .filter(|parent| **parent != session.cli_session_id)
            .cloned();
    }
}

fn session_files(root: &Path) -> Vec<(PathBuf, SystemTime)> {
    let read = |dir: &Path| -> Vec<fs::DirEntry> { fs::read_dir(dir).map(|entries| entries.flatten().collect()).unwrap_or_default() };
    read(root)
        .iter()
        .flat_map(|org| read(&org.path()))
        .flat_map(|account| read(&account.path()))
        .filter_map(|entry| {
            let path = entry.path();
            let wanted = path.extension().is_some_and(|ext| ext == "json")
                && path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("local_"));
            let modified = wanted.then(|| entry.metadata().ok().and_then(|meta| meta.modified().ok())).flatten()?;
            Some((path, modified))
        })
        .collect()
}

pub fn parse(text: &str) -> Option<DesktopSession> {
    let record: Value = serde_json::from_str(text).ok()?;
    let string = |key: &str| {
        record[key].as_str().map(str::trim).filter(|value| !value.is_empty()).map(str::to_string)
    };
    Some(DesktopSession {
        cli_session_id: string("cliSessionId")?,
        title: string("title").as_deref().and_then(display_title),
        user_titled: record["titleSource"] == "user",
        model: string("model"),
        effort: string("effort"),
        local_id: string("sessionId"),
        spawned_from: record["spawnedFrom"]["sessionId"]
            .as_str()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string),
        parent_id: None,
    })
}

pub fn merge(summary: &mut AgentSessionSummary, desktop: Option<&DesktopSession>) {
    let Some(desktop) = desktop else {
        return;
    };
    if let Some(title) = desktop.title.clone() {
        summary.title = Some(title);
        summary.title_source = Some(if desktop.user_titled { TITLE_FROM_RENAME } else { TITLE_FROM_AGENT });
    }
    summary.model = summary.model.take().or_else(|| desktop.model.clone());
    summary.effort = summary.effort.take().or_else(|| desktop.effort.clone());
    summary.parent_id = desktop.parent_id.clone();
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"sessionId":"local_7a1d","cliSessionId":"ffd62372-e4a7","cwd":"/work/fuyu",
        "title":"B37 WorkBuddy 在 macOS 上判断会话已退出","titleSource":"tool","model":"claude-opus-5-5",
        "effort":"medium","isArchived":false}"#;

    #[test]
    fn parses_code_tab_session() {
        let session = parse(SAMPLE).unwrap();
        assert_eq!(session.cli_session_id, "ffd62372-e4a7");
        assert_eq!(session.title.as_deref(), Some("B37 WorkBuddy 在 macOS 上判断会话已退出"));
        assert!(!session.user_titled);
        assert_eq!(session.model.as_deref(), Some("claude-opus-5-5"));
        assert_eq!(parse(r#"{"title":"no cli id"}"#), None);
        assert_eq!(parse("not json"), None);
    }

    #[test]
    fn merges_into_cli_session() {
        let mut summary = AgentSessionSummary {
            provider: "claudeCode",
            session_id: "ffd62372-e4a7".into(),
            cwd: None,
            title: Some("first prompt".into()),
            title_source: Some("prompt"),
            model: Some("claude-sonnet-5-5".into()),
            effort: None,
            phase: "completed",
            last_message: None,
            reply_marker: None,
            reply_asks: false,
            updated_at: 0,
            host: None,
            turn_started_at: None,
            last_prompt: None,
            current_tool: None,
            permission_mode: None,
            subagents: 0,
            background_tasks: 0,
            compacting: false,
            todos: None,
            closed: false,
            context_tokens: None,
            context_percent: None,
            remote_host: None,
            parent_id: None,
            failure_reason: None,
        };
        let mut session = parse(SAMPLE).unwrap();
        session.user_titled = true;
        merge(&mut summary, Some(&session));
        assert_eq!(summary.title, session.title);
        assert_eq!(summary.title_source, Some(TITLE_FROM_RENAME));
        assert_eq!(summary.model.as_deref(), Some("claude-sonnet-5-5"));
        assert_eq!(summary.effort.as_deref(), Some("medium"));
        assert_eq!(summary.parent_id, None);
    }

    #[test]
    fn links_spawned_sessions_to_parent() {
        let record = |local: &str, cli: &str, parent: Option<&str>| {
            let spawned = parent.map_or(String::new(), |parent| {
                format!(r#","spawnedFrom":{{"sessionId":"{parent}","taskId":"task_1","sideSession":true}}"#)
            });
            parse(&format!(r#"{{"sessionId":"{local}","cliSessionId":"{cli}","title":"t"{spawned}}}"#)).unwrap()
        };
        let mut found: HashMap<String, DesktopSession> = [
            record("local_a", "cli-a", None),
            record("local_b", "cli-b", Some("local_a")),
            record("local_c", "cli-c", Some("local_b")),
            record("local_d", "cli-d", Some("local_gone")),
            record("local_e", "cli-e", Some("local_e")),
        ]
        .into_iter()
        .map(|session| (session.cli_session_id.clone(), session))
        .collect();
        assert_eq!(found["cli-b"].spawned_from.as_deref(), Some("local_a"));
        link_parents(&mut found);
        assert_eq!(found["cli-a"].parent_id, None);
        assert_eq!(found["cli-b"].parent_id.as_deref(), Some("cli-a"));
        assert_eq!(found["cli-c"].parent_id.as_deref(), Some("cli-b"));
        assert_eq!(found["cli-d"].parent_id, None);
        assert_eq!(found["cli-e"].parent_id, None);
    }

    #[test]
    fn reads_sessions_from_account_folders() {
        let home = std::env::temp_dir().join(format!("fuyu-claude-desktop-{}", std::process::id()));
        let account = app_dir(&home).join(SESSIONS_DIR).join("org").join("acct");
        fs::create_dir_all(account.join("waiting-input")).unwrap();
        fs::write(account.join("local_1.json"), SAMPLE).unwrap();
        fs::write(account.join("scheduled-tasks.json"), "{}").unwrap();
        fs::write(
            account.join("local_2.json"),
            r#"{"sessionId":"local_9c2e","cliSessionId":"0b1e-child","spawnedFrom":{"sessionId":"local_7a1d"},"startChain":{"depth":1}}"#,
        )
        .unwrap();
        let found = sessions(&home, 0);
        assert_eq!(found.len(), 2);
        assert!(found.contains_key("ffd62372-e4a7"));
        assert_eq!(found["0b1e-child"].parent_id.as_deref(), Some("ffd62372-e4a7"));
        let msix = home.join("AppData/Local/Packages/Claude_pzs8sxrjxfjjc/LocalCache/Roaming/Claude");
        let packaged = msix.join(SESSIONS_DIR).join("org").join("acct");
        fs::create_dir_all(&packaged).unwrap();
        fs::write(packaged.join("local_3.json"), r#"{"sessionId":"local_5d08","cliSessionId":"msix-cli","spawnedFrom":{"sessionId":"local_9c2e"}}"#).unwrap();
        let found = sessions(&home, 0);
        assert_eq!(found["msix-cli"].parent_id.as_deref(), Some("0b1e-child"));
        let moved = home.join("AppData/Local/Claude-Data/claude_pzs8sxrjxfjjc").join(SESSIONS_DIR).join("org").join("acct");
        fs::create_dir_all(&moved).unwrap();
        fs::write(moved.join("local_4.json"), r#"{"sessionId":"local_77aa","cliSessionId":"moved-cli","spawnedFrom":{"sessionId":"local_5d08"}}"#).unwrap();
        let found = sessions(&home, 0);
        assert_eq!(found["moved-cli"].parent_id.as_deref(), Some("msix-cli"));
        assert!(sessions(&home, i64::MAX).is_empty());
        let _ = fs::remove_dir_all(&home);
    }
}

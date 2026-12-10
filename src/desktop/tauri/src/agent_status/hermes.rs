use std::{
    collections::HashSet,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant, SystemTime},
};

use rusqlite::{types::ValueRef, Connection, OpenFlags};

use super::harness::{Harness, ScanRoots};
use super::markers::AGENT_RUNNING_STALE_AFTER_MS;
use super::session_scan::pick_title;
use super::sessions::{parse_timestamp_ms, session_phase, AgentSessionSummary, TurnState};
use super::title::{display_title, folder_title};

pub(super) const PROVIDER: &str = "hermes";

pub(super) const HARNESS: Harness = Harness {
    id: PROVIDER,
    hooks: None,
    status_light: None,
    sessions: Some(|roots: &ScanRoots, now, window_ms| match roots.local_app_dir {
        Some(_) => sessions(roots.home_dir, now, window_ms),
        None => Vec::new(),
    }),
    remote: None,
};

const HOME_ENV: &str = "HERMES_HOME";
const STATE_DB: &str = "state.db";
const PROFILES_DIR: &str = "profiles";
const MAX_ROWS_PER_DB: usize = 24;
const MAX_CACHED_DBS: usize = 16;
const DB_CACHE_TTL: Duration = Duration::from_secs(30 * 60);

type Stamp = (u64, Option<SystemTime>, u64, Option<SystemTime>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Stored {
    pub(super) summary: AgentSessionSummary,
    pub(super) state: TurnState,
}

struct CachedDb {
    path: PathBuf,
    profile: Option<String>,
    stamp: Stamp,
    since: i64,
    rows: Vec<Stored>,
    touched_at: Instant,
}

static CACHE: Mutex<Vec<CachedDb>> = Mutex::new(Vec::new());

pub(super) fn prompt_files(_home_dir: &Path) -> Vec<PathBuf> {
    Vec::new()
}

fn process_env(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

fn dedup_key(path: &Path) -> String {
    let normalized = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = normalized.to_string_lossy();
    if cfg!(windows) {
        text.to_ascii_lowercase()
    } else {
        text.into_owned()
    }
}

pub(super) fn candidate_roots(home_dir: &Path, env: &impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    if let Some(custom) = super::config_dirs::override_for(PROVIDER) {
        return vec![custom];
    }
    let mut roots = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |dir: PathBuf| {
        if dir.as_os_str().is_empty() {
            return;
        }
        let key = dedup_key(&dir);
        if seen.insert(key) {
            roots.push(dir);
        }
    };
    if let Some(custom) = env(HOME_ENV).filter(|value| !value.is_empty()) {
        push(PathBuf::from(custom));
    }
    if let Some(local_app_data) = env("LOCALAPPDATA").filter(|value| !value.is_empty()) {
        let base = PathBuf::from(local_app_data);
        push(base.join("hermes"));
        push(base.join(".hermes"));
    }
    push(home_dir.join(".hermes"));
    if cfg!(windows) {
        push(home_dir.join("AppData").join("Local").join("hermes"));
    }
    roots
}

pub(super) fn database_paths(home_dir: &Path, env: &impl Fn(&str) -> Option<OsString>) -> Vec<(Option<String>, PathBuf)> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut push_db = |profile: Option<String>, db: PathBuf| {
        if !db.is_file() {
            return;
        }
        if seen.insert(dedup_key(&db)) {
            found.push((profile, db));
        }
    };
    for root in candidate_roots(home_dir, env) {
        if !root.is_dir() {
            continue;
        }
        push_db(None, root.join(STATE_DB));
        let profiles_dir = root.join(PROFILES_DIR);
        if !profiles_dir.is_dir() {
            continue;
        }
        let mut profiles: Vec<(String, PathBuf)> = fs::read_dir(&profiles_dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if !path.is_dir() {
                    return None;
                }
                let name = entry.file_name().to_string_lossy().trim().to_string();
                (!name.is_empty()).then_some((name, path.join(STATE_DB)))
            })
            .collect();
        profiles.sort_by(|left, right| left.0.cmp(&right.0));
        for (name, db) in profiles {
            push_db(Some(name), db);
        }
    }
    found
}

fn sessions(home_dir: &Path, now: i64, window_ms: i64) -> Vec<AgentSessionSummary> {
    sessions_with(home_dir, &process_env, now, window_ms)
}

pub(super) fn sessions_with(
    home_dir: &Path,
    env: &impl Fn(&str) -> Option<OsString>,
    now: i64,
    window_ms: i64,
) -> Vec<AgentSessionSummary> {
    let since = now - window_ms;
    let mut results = Vec::new();
    let mut seen_ids = HashSet::new();
    for (profile, db) in database_paths(home_dir, env) {
        for row in cached_rows(&db, profile.as_deref(), since) {
            if !seen_ids.insert(row.summary.session_id.clone()) {
                continue;
            }
            let mut summary = row.summary;
            summary.phase = session_phase(row.state, now - summary.updated_at, AGENT_RUNNING_STALE_AFTER_MS);
            results.push(summary);
        }
    }
    results
}

fn prune_cache(cache: &mut Vec<CachedDb>, now: Instant) {
    cache.retain(|entry| now.saturating_duration_since(entry.touched_at) <= DB_CACHE_TTL);
}

fn stamp(db: &Path) -> Option<Stamp> {
    let main = fs::metadata(db).ok()?;
    let wal = fs::metadata(with_suffix(db, "-wal")).ok();
    Some((
        main.len(),
        main.modified().ok(),
        wal.as_ref().map_or(0, fs::Metadata::len),
        wal.and_then(|meta| meta.modified().ok()),
    ))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

fn cached_rows(db: &Path, profile: Option<&str>, since: i64) -> Vec<Stored> {
    let now = Instant::now();
    let Some(stamp) = stamp(db) else {
        let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        prune_cache(&mut cache, now);
        cache.retain(|entry| entry.path != db);
        return Vec::new();
    };
    {
        let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        prune_cache(&mut cache, now);
        if let Some(entry) = cache
            .iter_mut()
            .find(|entry| entry.path == db && entry.profile.as_deref() == profile)
        {
            if entry.stamp == stamp && entry.since <= since {
                entry.touched_at = now;
                return entry
                    .rows
                    .iter()
                    .filter(|row| row.summary.updated_at >= since)
                    .cloned()
                    .collect();
            }
        }
    }
    let rows = read_database(db, profile, since).unwrap_or_default();
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    prune_cache(&mut cache, now);
    cache.retain(|entry| !(entry.path == db && entry.profile.as_deref() == profile));
    if cache.len() >= MAX_CACHED_DBS {
        cache.sort_by_key(|entry| entry.touched_at);
        let overflow = cache.len() + 1 - MAX_CACHED_DBS;
        cache.drain(..overflow);
    }
    cache.push(CachedDb {
        path: db.to_path_buf(),
        profile: profile.map(str::to_string),
        stamp,
        since,
        rows: rows.clone(),
        touched_at: Instant::now(),
    });
    rows
}

fn columns(conn: &Connection, table: &str) -> rusqlite::Result<Option<HashSet<String>>> {
    let mut statement = conn.prepare("SELECT name FROM pragma_table_info(?1)")?;
    let names = statement
        .query_map([table], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<HashSet<_>>>()?;
    Ok((!names.is_empty()).then_some(names))
}

fn col_or<'a>(columns: &HashSet<String>, name: &'a str, fallback: &'a str) -> &'a str {
    if columns.contains(name) { name } else { fallback }
}

fn parse_numeric_time_ms(value: f64) -> Option<i64> {
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    if value >= 1_000_000_000_000.0 {
        Some(value.round() as i64)
    } else {
        Some((value * 1000.0).round() as i64)
    }
}

pub(super) fn parse_sqlite_time_ms(value: ValueRef<'_>) -> Option<i64> {
    match value {
        ValueRef::Null | ValueRef::Blob(_) => None,
        ValueRef::Integer(number) => {
            if number <= 0 {
                None
            } else if number >= 1_000_000_000_000 {
                Some(number)
            } else {
                number.checked_mul(1000)
            }
        }
        ValueRef::Real(number) => parse_numeric_time_ms(number),
        ValueRef::Text(bytes) => {
            let text = std::str::from_utf8(bytes).ok()?.trim();
            if text.is_empty() {
                return None;
            }
            parse_timestamp_ms(text).or_else(|| text.parse::<f64>().ok().and_then(parse_numeric_time_ms))
        }
    }
}

fn has_ended(value: ValueRef<'_>) -> bool {
    match value {
        ValueRef::Null => false,
        ValueRef::Integer(number) => number > 0,
        ValueRef::Real(number) => number.is_finite() && number > 0.0,
        ValueRef::Text(bytes) => std::str::from_utf8(bytes).is_ok_and(|text| !text.trim().is_empty()),
        ValueRef::Blob(bytes) => !bytes.is_empty(),
    }
}

fn clean_text(raw: Option<String>) -> Option<String> {
    raw.map(|text| text.trim().to_string()).filter(|text| !text.is_empty())
}

pub(super) fn read_database(db: &Path, profile: Option<&str>, since: i64) -> rusqlite::Result<Vec<Stored>> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(db, flags)?;
    conn.busy_timeout(Duration::from_millis(250))?;
    let Some(cols) = columns(&conn, "sessions")? else {
        return Ok(Vec::new());
    };
    if !cols.contains("id") || (!cols.contains("last_activity_at") && !cols.contains("started_at")) {
        return Ok(Vec::new());
    }
    let title_expr = match (cols.contains("title"), cols.contains("display_name")) {
        (true, true) => "COALESCE(NULLIF(TRIM(title), ''), NULLIF(TRIM(display_name), ''))",
        (true, false) => "title",
        (false, true) => "display_name",
        (false, false) => "NULL",
    };
    let active_expr = match (cols.contains("last_activity_at"), cols.contains("started_at")) {
        (true, true) => "COALESCE(last_activity_at, started_at)",
        (true, false) => "last_activity_at",
        (false, true) => "started_at",
        (false, false) => "NULL",
    };
    let mut filters = Vec::new();
    if cols.contains("parent_session_id") {
        filters.push("parent_session_id IS NULL");
    }
    if cols.contains("archived") {
        filters.push("COALESCE(archived, 0) = 0");
    }
    if cols.contains("hidden") {
        filters.push("COALESCE(hidden, 0) = 0");
    }
    let where_clause = if filters.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", filters.join(" AND "))
    };
    let sql = format!(
        "SELECT CAST(id AS TEXT), {title_expr}, {model}, {cwd}, {ended}, {active_expr} FROM sessions{where_clause}",
        model = col_or(&cols, "model", "NULL"),
        cwd = col_or(&cols, "cwd", "NULL"),
        ended = col_or(&cols, "ended_at", "NULL"),
    );
    let mut statement = conn.prepare(&sql)?;
    let mut rows = Vec::new();
    let mut query = statement.query([])?;
    while let Some(row) = query.next()? {
        let id = match row.get::<_, Option<String>>(0)? {
            Some(id) if !id.trim().is_empty() => id.trim().to_string(),
            _ => continue,
        };
        let Some(updated_at) = row.get_ref(5).ok().and_then(parse_sqlite_time_ms) else {
            continue;
        };
        if updated_at < since {
            continue;
        }
        let raw_title = clean_text(row.get::<_, Option<String>>(1).ok().flatten()).and_then(|text| display_title(&text));
        let model = clean_text(row.get::<_, Option<String>>(2).ok().flatten());
        let cwd = clean_text(row.get::<_, Option<String>>(3).ok().flatten());
        let ended = row.get_ref(4).ok().is_some_and(has_ended);
        let (base_title, title_source) = pick_title(None, raw_title, None, cwd.as_deref().and_then(folder_title));
        let title = match (profile, base_title) {
            (Some(name), Some(text)) => Some(format!("[{name}] {text}")),
            (Some(name), None) => Some(name.to_string()),
            (None, text) => text,
        };
        let session_id = match profile {
            Some(name) => format!("{name}:{id}"),
            None => id,
        };
        let state = if ended { TurnState::Done } else { TurnState::Working };
        rows.push(Stored {
            summary: AgentSessionSummary {
                provider: PROVIDER,
                session_id,
                cwd,
                title,
                title_source,
                model,
                effort: None,
                phase: if ended { "completed" } else { "running" },
                last_message: None,
                reply_marker: None,
                reply_asks: false,
                updated_at,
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
                remote_host: None,
                context_tokens: None,
                context_percent: None,
                parent_id: None,
            },
            state,
        });
    }
    rows.sort_by_key(|row| std::cmp::Reverse(row.summary.updated_at));
    rows.truncate(MAX_ROWS_PER_DB);
    Ok(rows)
}

#[cfg(test)]
#[path = "hermes_tests.rs"]
mod tests;

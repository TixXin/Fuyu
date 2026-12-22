mod breakdown;
pub(in crate::agent_status) mod entries;
pub(in crate::agent_status) mod ledger;
mod prices;
mod totals;
#[cfg(test)]
mod archive_tests;
#[cfg(test)]
mod tests;

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, PoisonError},
};

use chrono::{Datelike, Duration as Days, Local, NaiveDate, TimeZone};
use serde::Serialize;

use breakdown::breakdown;
pub use breakdown::CostBreakdown;
use ledger::{jsonl_files, Kind, Ledger};
pub use totals::CostTotals;
use totals::{totals, Periods, BLOCK_MS};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCost {
    pub claude: CostTotals,
    pub codex: CostTotals,
    pub breakdown: CostBreakdown,
    pub day_start: i64,
    pub week_start: i64,
    pub read_at: i64,
    pub prices_updated_at: Option<i64>,
}

fn ledger() -> &'static Mutex<Ledger> {
    static LEDGER: OnceLock<Mutex<Ledger>> = OnceLock::new();
    LEDGER.get_or_init(|| Mutex::new(Ledger::default()))
}

fn local_midnight(date: NaiveDate) -> Option<i64> {
    Local.from_local_datetime(&date.and_hms_opt(0, 0, 0)?).earliest().map(|at| at.timestamp_millis())
}

fn periods(now_ms: i64) -> Option<Periods> {
    let today = Local.timestamp_millis_opt(now_ms).single()?.date_naive();
    let monday = today - Days::days(i64::from(today.weekday().num_days_from_monday()));
    Some(Periods { now_ms, day_start: local_midnight(today)?, week_start: local_midnight(monday)? })
}

fn claude_roots(home_dir: &Path) -> Vec<PathBuf> {
    if let Some(custom) = super::config_dirs::override_for(super::claude_code::PROVIDER) {
        return vec![custom.join("projects")];
    }
    let configured: Vec<PathBuf> = super::config_dirs::process_env("CLAUDE_CONFIG_DIR")
        .and_then(|value| value.into_string().ok())
        .map(|value| value.split(',').map(str::trim).filter(|dir| !dir.is_empty()).map(PathBuf::from).filter(|dir| dir.is_absolute()).collect())
        .unwrap_or_default();
    let roots = if configured.is_empty() { vec![home_dir.join(".config").join("claude"), home_dir.join(".claude")] } else { configured };
    roots.into_iter().map(|root| root.join("projects")).collect()
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36 && text.char_indices().all(|(index, ch)| if matches!(index, 8 | 13 | 18 | 23) { ch == '-' } else { ch.is_ascii_hexdigit() })
}

fn session_key(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let name = name.strip_suffix(".zst").unwrap_or(name);
    let stem = name.strip_suffix(".jsonl").unwrap_or(name);
    let tail = stem.len().checked_sub(36).and_then(|start| stem.get(start..));
    Some(tail.filter(|id| is_uuid(id)).map_or_else(|| name.to_string(), str::to_ascii_lowercase))
}

fn codex_files(codex_home: &Path, since_ms: i64) -> Vec<PathBuf> {
    let mut files = jsonl_files(&codex_home.join("sessions"), since_ms, true);
    let live: HashSet<String> = files.iter().filter_map(|path| session_key(path)).collect();
    files.extend(jsonl_files(&codex_home.join("archived_sessions"), since_ms, true).into_iter().filter(|path| session_key(path).is_some_and(|key| !live.contains(&key))));
    files
}

pub(in crate::agent_status) fn listed_files(home_dir: &Path, since_ms: i64) -> Vec<(PathBuf, Kind)> {
    let claude = claude_roots(home_dir).into_iter().flat_map(|root| jsonl_files(&root, since_ms, false)).map(|path| (path, Kind::Claude));
    let codex = codex_files(&super::codex_usage::codex_home(home_dir), since_ms).into_iter().map(|path| (path, Kind::Codex));
    let mut files: Vec<(PathBuf, Kind)> = claude.chain(codex).collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files.dedup_by(|a, b| a.0 == b.0);
    files
}

pub fn read(home_dir: &Path, fuyu_home: Option<&Path>, now_ms: i64) -> Option<AgentCost> {
    let periods = periods(now_ms)?;
    let keep_after = periods.week_start.min(periods.day_start - BLOCK_MS) - BLOCK_MS;
    let files = listed_files(home_dir, keep_after);
    let mut ledger = ledger().lock().unwrap_or_else(PoisonError::into_inner);
    ledger.update(&files, keep_after);
    let claude_entries = ledger.entries(Kind::Claude, &files);
    let codex_entries = ledger.entries(Kind::Codex, &files);
    let (claude, codex, breakdown, prices_updated_at) = prices::with_table(fuyu_home, |table, updated_at| {
        (
            totals(&claude_entries, table, periods),
            totals(&codex_entries, table, periods),
            breakdown(&claude_entries, &codex_entries, table, periods),
            updated_at,
        )
    });
    if let Some(home) = fuyu_home {
        prices::refresh_if_stale(home.to_path_buf(), prices_updated_at, now_ms);
    }
    Some(AgentCost { claude, codex, breakdown, day_start: periods.day_start, week_start: periods.week_start, read_at: now_ms, prices_updated_at })
}

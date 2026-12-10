mod breakdown;
mod entries;
mod ledger;
mod prices;
mod totals;
#[cfg(test)]
mod tests;

use std::{
    env,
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
    pub(crate) claude: CostTotals,
    pub(crate) codex: CostTotals,
    pub(crate) breakdown: CostBreakdown,
    pub(crate) day_start: i64,
    pub(crate) week_start: i64,
    pub(crate) read_at: i64,
    pub(crate) prices_updated_at: Option<i64>,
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
    let configured: Vec<PathBuf> = env::var("CLAUDE_CONFIG_DIR")
        .ok()
        .map(|value| value.split(',').map(str::trim).filter(|dir| !dir.is_empty()).map(PathBuf::from).filter(|dir| dir.is_absolute()).collect())
        .unwrap_or_default();
    let roots = if configured.is_empty() { vec![home_dir.join(".config").join("claude"), home_dir.join(".claude")] } else { configured };
    roots.into_iter().map(|root| root.join("projects")).collect()
}

fn listed_files(home_dir: &Path, since_ms: i64) -> Vec<(PathBuf, Kind)> {
    let claude = claude_roots(home_dir).into_iter().flat_map(|root| jsonl_files(&root, since_ms, false)).map(|path| (path, Kind::Claude));
    let codex_sessions = super::codex_usage::codex_home(home_dir).join("sessions");
    let codex = jsonl_files(&codex_sessions, since_ms, true).into_iter().map(|path| (path, Kind::Codex));
    let mut files: Vec<(PathBuf, Kind)> = claude.chain(codex).collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files.dedup_by(|a, b| a.0 == b.0);
    files
}

pub(super) fn read(home_dir: &Path, fuyu_home: Option<&Path>, now_ms: i64) -> Option<AgentCost> {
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

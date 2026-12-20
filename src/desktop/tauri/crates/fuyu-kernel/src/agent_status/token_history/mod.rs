mod scan;
mod store;
#[cfg(test)]
mod tests;

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, PoisonError},
    thread,
    time::Duration,
};

use chrono::Local;

pub use store::{
    DayTokens, FileRecord, HistoryStore, TokenCounts, TokenHistoryDay, TokenHistoryResponse,
    TokenSource, HISTORY_FILE_NAME, HISTORY_VERSION, KEEP_DAYS, MAX_FILE_ENTRIES,
    MAX_HISTORY_BYTES,
};

use scan::{discover_files, needs_parse, parse_batch, FileMeta};
use store::{cutoff_date_key, cutoff_millis, format_date, local_date};

pub const SCAN_INTERVAL_MS: i64 = 10 * 60 * 1000;
const SCAN_BATCH_SIZE: usize = 24;
const BATCH_PAUSE_MS: u64 = 15;

#[derive(Default)]
struct Runtime {
    home: Option<PathBuf>,
    loaded: bool,
    scanning: bool,
    generation: u64,
    last_scan_finished_ms: i64,
    store: HistoryStore,
}

fn runtime() -> &'static Mutex<Runtime> {
    static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();
    RUNTIME.get_or_init(|| Mutex::new(Runtime::default()))
}

struct ScanGuard {
    generation: u64,
}

impl Drop for ScanGuard {
    fn drop(&mut self) {
        let mut state = runtime().lock().unwrap_or_else(PoisonError::into_inner);
        if state.generation == self.generation {
            state.scanning = false;
        }
    }
}

fn should_scan(state: &Runtime, now_ms: i64) -> bool {
    !state.scanning
        && (state.last_scan_finished_ms == 0
            || now_ms.saturating_sub(state.last_scan_finished_ms) >= SCAN_INTERVAL_MS)
}

fn run_scan_worker(home_dir: PathBuf, fuyu_home: Option<PathBuf>, started_ms: i64, generation: u64) {
    let _guard = ScanGuard { generation };
    let today = local_date(started_ms).unwrap_or_else(|| Local::now().date_naive());
    let today_key = format_date(today);
    let cutoff = cutoff_date_key(today);
    let cutoff_ms = cutoff_millis(today);
    let files = discover_files(&home_dir, cutoff_ms, MAX_FILE_ENTRIES);
    let active: HashSet<String> = files.iter().map(|file| file.key.clone()).collect();

    let (changed, has_missing) = {
        let state = runtime().lock().unwrap_or_else(PoisonError::into_inner);
        let changed: Vec<FileMeta> = files
            .into_iter()
            .filter(|file| needs_parse(&state.store, file))
            .collect();
        let has_missing = state.store.files.keys().any(|key| !active.contains(key));
        (changed, has_missing)
    };

    let mut dirty = false;
    for chunk in changed.chunks(SCAN_BATCH_SIZE) {
        let parsed = parse_batch(chunk, &cutoff);
        if !parsed.is_empty() {
            let mut state = runtime().lock().unwrap_or_else(PoisonError::into_inner);
            if state.generation != generation {
                return;
            }
            for (key, record) in parsed {
                state.store.upsert_file(key, record);
            }
            state.store.rebuild_days();
            state.store.updated_at = chrono::Utc::now().timestamp_millis();
            dirty = true;
        }
        if changed.len() > SCAN_BATCH_SIZE {
            thread::sleep(Duration::from_millis(BATCH_PAUSE_MS));
        }
    }

    let finished_ms = chrono::Utc::now().timestamp_millis();
    let to_save = {
        let mut state = runtime().lock().unwrap_or_else(PoisonError::into_inner);
        if state.generation != generation {
            return;
        }
        let removed = state.store.remove_missing_files(&active, &today_key);
        let before_days = state.store.days.len();
        state.store.prune(today, MAX_FILE_ENTRIES);
        let pruned = state.store.days.len() != before_days;
        if dirty || removed || pruned || has_missing {
            state.store.updated_at = finished_ms;
        }
        let should_persist = (dirty || removed || pruned)
            && (!state.store.days.is_empty() || !state.store.files.is_empty() || removed);
        should_persist.then(|| state.store.clone())
    };

    if let (Some(home), Some(mut snapshot)) = (fuyu_home, to_save) {
        if let Err(error) = snapshot.save(&home, MAX_HISTORY_BYTES) {
            eprintln!("Failed to save agent token history: {error}");
        }
    }

    let mut state = runtime().lock().unwrap_or_else(PoisonError::into_inner);
    if state.generation == generation {
        state.last_scan_finished_ms = finished_ms;
        state.scanning = false;
    }
}

pub fn read(home_dir: &Path, fuyu_home: Option<&Path>, now_ms: i64) -> TokenHistoryResponse {
    let fuyu_owned = fuyu_home.map(Path::to_path_buf);
    let mut state = runtime().lock().unwrap_or_else(PoisonError::into_inner);
    if !state.loaded || state.home != fuyu_owned {
        state.store = fuyu_owned
            .as_deref()
            .map(HistoryStore::load)
            .unwrap_or_default();
        state.home = fuyu_owned.clone();
        state.loaded = true;
        state.scanning = false;
        state.generation = state.generation.wrapping_add(1);
        state.last_scan_finished_ms = 0;
    }

    if should_scan(&state, now_ms) {
        state.generation = state.generation.wrapping_add(1);
        let generation = state.generation;
        state.scanning = true;
        let home_owned = home_dir.to_path_buf();
        let fuyu_for_worker = fuyu_owned;
        if let Err(error) = thread::Builder::new()
            .name("fuyu-token-history-scan".into())
            .spawn(move || run_scan_worker(home_owned, fuyu_for_worker, now_ms, generation))
        {
            if state.generation == generation {
                state.scanning = false;
            }
            eprintln!("Failed to start token history scan thread: {error}");
        }
    }

    state.store.to_response(state.scanning)
}

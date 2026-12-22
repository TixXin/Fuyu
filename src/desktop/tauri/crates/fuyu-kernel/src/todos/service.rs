use serde_json::{json, Value};
use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Condvar, Mutex, MutexGuard, PoisonError,
    },
    thread,
    time::{Duration, Instant},
};

pub use super::loaded::{
    apply_loaded, call_on_loaded, change_payload, changed_fields, complete_todo_loaded, load_existing_file, patched,
    rollover_loaded, rollover_with_export_loaded, without_conflicts, AppliedTodosChange, Loaded, OutsideChanges,
    TodosChange,
};
use super::{
    calls::{self, CallError},
    focus::{self, FocusEvent},
    loaded::{
        call_on_loaded_inner, commit_outside_change, complete_todo_inner, now_ms, rollover_with_export_inner, stamped,
    },
    markdown::MarkdownOptions,
    migration::{self, LocalTodoKeys, TodosSnapshot, FILE_NAME},
    model::{is_date, ScheduledTodo, TodoItem, TodosData, TodosFile, FILE_VERSION},
    prefs::TodoPrefs,
    recovery::{self, Notice},
    recurrence::{HolidayMark, RecurrenceConfig},
    reminders,
    rollover::{self, RolloverTodosRequest, RolloverTodosResult},
    stamps,
    store::{self, LoadError},
};
use crate::{
    events::Target,
    runtime::KernelEnv,
    settings::SETTINGS_KEY,
    sync::clock,
};

pub const CHANGED_EVENT: &str = "todos-changed";
pub const CHANGED_HOST_EVENT: &str = "todos.changed";
pub const FOCUS_HOST_EVENT: &str = "todos.focus";
pub const EVENT_GROUP: &str = "todos";
pub const TODO_PREFS_KEY: &str = "fuyu-todo-prefs";
pub const TODO_SAVE_DIRECTORY_KEY: &str = "fuyu-save-directory";

enum Source {
    Pending,
    File {
        loaded: Box<Loaded>,
        page_checked: bool,
        mutated: bool,
    },
    Local,
}

#[derive(Debug, Clone)]
pub struct TodoConfig {
    pub dir: PathBuf,
    pub legacy_save_dir: Option<String>,
    pub default_save_dir: Option<String>,
    pub app_version: String,
}

#[derive(Default)]
struct WorkerState {
    desired: bool,
    running: bool,
    generation: u64,
    rung: bool,
}

pub struct TodoService {
    config: TodoConfig,
    env: KernelEnv,
    source: Mutex<Source>,
    notice: Mutex<Option<Notice>>,
    recurrence: Mutex<RecurrenceConfig>,
    decided: Condvar,
    worker: Mutex<WorkerState>,
    worker_alive: AtomicBool,
    worker_bell: Condvar,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn host_notice(payload: &Value) -> Option<Value> {
    let fields = payload["fields"].as_array()?;
    let date = &payload["data"]["date"];
    if fields.iter().any(|field| field != "notes" && field != "dailyNote") {
        return Some(json!({ "date": date }));
    }
    fields
        .iter()
        .any(|field| field == "dailyNote")
        .then(|| json!({ "date": date, "noteOnly": true }))
}

fn snapshot(file: &TodosFile, notice: Option<&Notice>) -> TodosSnapshot {
    TodosSnapshot {
        revision: file.revision,
        data: file.data.clone(),
        notice: notice.map(|notice| notice.kind),
        backup_at: notice.and_then(|notice| notice.backup_at),
        kept_file: notice.and_then(|notice| notice.kept_file.clone()),
    }
}

impl TodoService {
    pub fn new(config: TodoConfig, env: KernelEnv) -> Self {
        let notice = recovery::restore(&config.dir).unwrap_or_else(|error| {
            eprintln!("failed to restore the todos from their backup: {error}");
            None
        });
        let initial = match load_existing_file(&config.dir) {
            Some(loaded) => Source::File {
                loaded: Box::new(loaded),
                page_checked: false,
                mutated: false,
            },
            None => Source::Pending,
        };
        Self {
            config,
            env,
            source: Mutex::new(initial),
            notice: Mutex::new(notice),
            recurrence: Mutex::new(RecurrenceConfig::default()),
            decided: Condvar::new(),
            worker: Mutex::new(WorkerState::default()),
            worker_alive: AtomicBool::new(false),
            worker_bell: Condvar::new(),
        }
    }

    pub fn env(&self) -> &KernelEnv {
        &self.env
    }

    pub fn paths(&self) -> (PathBuf, Option<String>, Option<String>) {
        (
            self.config.dir.clone(),
            self.config.legacy_save_dir.clone(),
            self.config.default_save_dir.clone(),
        )
    }

    pub fn open_or_create(&self, date: &str) -> Result<TodosSnapshot, String> {
        let mut source = lock(&self.source);
        if let Source::File { loaded, .. } = &*source {
            return Ok(snapshot(&loaded.file, None));
        }
        let notice = recovery::restore(&self.config.dir)?;
        let path = self.config.dir.join(FILE_NAME);
        let loaded = if store::load(&path).map_err(|error| error.message().to_string())?.is_some() {
            load_existing_file(&self.config.dir).ok_or("todos.json disappeared while reading it.")?
        } else {
            let file = TodosFile {
                version: FILE_VERSION,
                revision: 0,
                migration: None,
                data: TodosData {
                    date: date.to_owned(),
                    ..TodosData::default()
                },
            };
            store::save(&path, &file)?;
            Loaded {
                file,
                outside: OutsideChanges::default(),
            }
        };
        let mut told = lock(&self.notice);
        if notice.is_some() {
            *told = notice;
        }
        let out = snapshot(&loaded.file, told.as_ref());
        drop(told);
        *source = Source::File {
            loaded: Box::new(loaded),
            page_checked: true,
            mutated: false,
        };
        self.decided.notify_all();
        drop(source);
        self.wake_worker();
        Ok(out)
    }

    pub fn set_holiday_marks(&self, marks: HashMap<String, HolidayMark>, holiday_aware: bool) {
        let cleaned: HashMap<String, HolidayMark> = marks.into_iter().filter(|(date, _)| is_date(date)).collect();
        let mut cfg = lock(&self.recurrence);
        cfg.holiday_aware = holiday_aware;
        cfg.marks = cleaned;
        drop(cfg);
        self.wake_worker();
    }

    pub fn set_holiday_marks_from_host(&self, marks: HashMap<String, HolidayMark>) {
        let cleaned: HashMap<String, HolidayMark> = marks.into_iter().filter(|(date, _)| is_date(date)).collect();
        let mut cfg = lock(&self.recurrence);
        cfg.marks = cleaned;
        drop(cfg);
        self.wake_worker();
    }

    fn recurrence_config(&self) -> RecurrenceConfig {
        lock(&self.recurrence).clone()
    }

    pub fn wait_until_decided(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut source = lock(&self.source);
        while matches!(*source, Source::Pending) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            source = self
                .decided
                .wait_timeout(source, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        matches!(*source, Source::File { .. })
    }

    pub fn migrate(&self, keys: LocalTodoKeys, normalized: TodosData) -> Result<TodosSnapshot, String> {
        let mut source = lock(&self.source);
        if let Source::File {
            loaded,
            page_checked,
            mutated,
        } = &mut *source
        {
            if *page_checked || *mutated {
                *page_checked = true;
                return Ok(snapshot(&loaded.file, lock(&self.notice).as_ref()));
            }
        }
        let device = clock::with(|clock, _| clock.device().to_string());
        let mut normalized = normalized;
        stamps::fill_missing(&mut normalized, &device);
        let result = self.migrate_with_retry(&keys, normalized);
        let answer = match result {
            Ok((mut file, notice)) => {
                stamps::upgrade(&mut file, &device);
                clock::observe(stamps::all(&file.data));
                let mut told = lock(&self.notice);
                if notice.is_some() {
                    *told = notice;
                }
                let answer = Ok(snapshot(&file, told.as_ref()));
                drop(told);
                *source = Source::File {
                    loaded: Box::new(Loaded {
                        file,
                        outside: OutsideChanges::default(),
                    }),
                    page_checked: true,
                    mutated: false,
                };
                answer
            }
            Err(error) => {
                *source = Source::Local;
                Err(error)
            }
        };
        self.decided.notify_all();
        drop(source);
        self.wake_worker();
        answer
    }

    fn migrate_with_retry(
        &self,
        keys: &LocalTodoKeys,
        normalized: TodosData,
    ) -> Result<(TodosFile, Option<Notice>), String> {
        for _ in 0..3 {
            if !matches!(store::load(&self.config.dir.join(FILE_NAME)), Err(LoadError::Unreadable(_))) {
                break;
            }
            thread::sleep(Duration::from_millis(300));
        }
        migration::migrate(&self.config.dir, keys, normalized, &self.config.app_version)
    }

    pub fn current(&self) -> Result<TodosSnapshot, String> {
        match &*lock(&self.source) {
            Source::File { loaded, .. } => Ok(snapshot(&loaded.file, None)),
            Source::Pending => Err("The todos are not loaded yet.".into()),
            Source::Local => Err("The todos are kept by the island window (todos.json could not be used).".into()),
        }
    }

    pub fn apply(&self, change: &TodosChange, caller: Option<&str>) -> Result<AppliedTodosChange, String> {
        let recurrence_cfg = self.recurrence_config();
        let (result, saved, old_data, new_data) = {
            let mut source = lock(&self.source);
            let Source::File { loaded, mutated, .. } = &mut *source else {
                return Err("The todos are not kept in todos.json right now.".into());
            };
            let old = loaded.file.data.clone();
            let (result, saved) = apply_loaded(loaded, &self.config.dir, change, &recurrence_cfg, now_ms())?;
            let new = if saved.is_some() {
                *mutated = true;
                Some(loaded.file.data.clone())
            } else {
                None
            };
            (result, saved, old, new)
        };
        if let Some(payload) = saved {
            self.announce(payload, caller);
            if let Some(new_data) = &new_data {
                self.emit_focus_events(&old_data, new_data);
            }
            self.env.hooks.notify_sync_change();
            self.wake_worker();
        }
        Ok(result)
    }

    pub fn rollover(&self, req: &RolloverTodosRequest, caller: Option<&str>) -> Result<RolloverTodosResult, String> {
        let recurrence_cfg = self.recurrence_config();
        let (result, payload, old_data) = {
            let mut source = lock(&self.source);
            let Source::File { loaded, mutated, .. } = &mut *source else {
                return Err("The todos are not kept in todos.json right now.".into());
            };
            let old = loaded.file.data.clone();
            let (result, payload) = rollover_with_export_inner(
                loaded,
                &self.config.dir,
                req,
                &recurrence_cfg,
                &MarkdownOptions::default(),
                None,
                now_ms(),
            )?;
            if result.rolled_over {
                *mutated = true;
            }
            (result, payload, old)
        };
        if let Some(payload) = payload {
            self.announce(payload, caller);
        }
        if result.rolled_over {
            self.emit_focus_events(&old_data, &result.data);
            self.env.hooks.notify_sync_change();
            self.wake_worker();
        }
        Ok(result)
    }

    pub fn run_background_rollover(
        &self,
        target_date: &str,
        carry_over: bool,
        prefs: &TodoPrefs,
        save_dir: Option<&str>,
        now_ms: u64,
    ) -> Result<Option<Vec<ScheduledTodo>>, String> {
        let recurrence_cfg = self.recurrence_config();
        let md_opts = MarkdownOptions::from_prefs(prefs);
        let (result, payload, old_data) = {
            let mut source = lock(&self.source);
            let Source::File { loaded, mutated, .. } = &mut *source else {
                return Ok(None);
            };
            if is_date(&loaded.file.data.date) && loaded.file.data.date.as_str() >= target_date {
                return Ok(None);
            }
            let req = RolloverTodosRequest {
                expected_date: loaded.file.data.date.clone(),
                target_date: target_date.to_string(),
                carry_over_incomplete: carry_over,
                note_template: prefs.note_template.clone(),
                archive_retention_days: prefs.archive_retention_days,
                holiday_aware: Some(prefs.recurrence_holiday_aware),
                left_behind_scheduled: Vec::new(),
            };
            let old = loaded.file.data.clone();
            let (result, payload) =
                rollover_with_export_inner(loaded, &self.config.dir, &req, &recurrence_cfg, &md_opts, save_dir, now_ms)?;
            if result.rolled_over {
                *mutated = true;
            }
            (result, payload, old)
        };
        if let Some(payload) = payload {
            self.announce(payload, None);
        }
        if !result.rolled_over {
            return Ok(None);
        }
        self.emit_focus_events(&old_data, &result.data);
        self.env.hooks.notify_sync_change();
        Ok(Some(result.promoted_due))
    }

    pub fn promote_due_scheduled(&self, live_date: &str) -> Result<Vec<ScheduledTodo>, String> {
        let (due, payload) = {
            let mut source = lock(&self.source);
            let Source::File { loaded, mutated, .. } = &mut *source else {
                return Ok(Vec::new());
            };
            let Some((next_data, due)) = rollover::plan_due_promotion(&loaded.file.data, live_date) else {
                return Ok(Vec::new());
            };
            let data = stamped(&loaded.file.data, next_data);
            let next = TodosFile {
                revision: loaded.file.revision + 1,
                data,
                ..loaded.file.clone()
            };
            store::save(&self.config.dir.join(FILE_NAME), &next)?;
            *mutated = true;
            let payload = commit_outside_change(loaded, next, Vec::new());
            (due, payload)
        };
        self.announce(payload, None);
        self.env.hooks.notify_sync_change();
        Ok(due)
    }

    pub fn snapshot_for_reminders(&self) -> Option<(String, Vec<TodoItem>)> {
        let source = lock(&self.source);
        let Source::File { loaded, .. } = &*source else {
            return None;
        };
        Some((loaded.file.data.date.clone(), loaded.file.data.todos.clone()))
    }

    pub fn complete_todo(&self, todo_id: &str) -> Result<bool, String> {
        let recurrence_cfg = self.recurrence_config();
        let completed = {
            let mut source = lock(&self.source);
            let Source::File { loaded, mutated, .. } = &mut *source else {
                return Ok(false);
            };
            let done = complete_todo_inner(loaded, &self.config.dir, todo_id, &recurrence_cfg, now_ms())?;
            if done.is_some() {
                *mutated = true;
            }
            done
        };
        let Some((old_data, new_data, payload)) = completed else {
            return Ok(false);
        };
        self.announce(payload, None);
        self.emit_focus_events(&old_data, &new_data);
        self.env.hooks.notify_sync_change();
        self.wake_worker();
        Ok(true)
    }

    pub fn complete_from_reminder(&self, id: &str) -> bool {
        let Some(todo_id) = reminders::todo_id_for_reminder(id) else {
            return false;
        };
        match self.complete_todo(todo_id) {
            Ok(completed) => {
                if completed {
                    let prefs = TodoPrefs::from_raw(self.env.settings.text(TODO_PREFS_KEY).as_deref());
                    if prefs.completion_sound && !self.env.reminders.paused() {
                        self.env.hooks.play_completion_sound();
                    }
                }
                completed
            }
            Err(error) => {
                eprintln!("failed to complete todo from reminder {id}: {error}");
                false
            }
        }
    }

    pub fn credit_focus(&self, todo_id: &str, minutes: u64, due_only: bool) -> Result<bool, String> {
        let payload = {
            let mut source = lock(&self.source);
            let Source::File { loaded, mutated, .. } = &mut *source else {
                return Ok(false);
            };
            let Some(next_data) = focus::credit_focus(&loaded.file.data, todo_id, minutes, due_only, now_ms()) else {
                return Ok(false);
            };
            let data = stamped(&loaded.file.data, next_data);
            if data == loaded.file.data {
                return Ok(false);
            }
            let next = TodosFile {
                revision: loaded.file.revision + 1,
                data,
                ..loaded.file.clone()
            };
            store::save(&self.config.dir.join(FILE_NAME), &next)?;
            *mutated = true;
            Some(commit_outside_change(loaded, next, Vec::new()))
        };
        if let Some(payload) = payload {
            self.announce(payload, None);
            self.env.hooks.notify_sync_change();
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn call(&self, method: &str, params: &Value) -> Option<Result<Value, CallError>> {
        if !calls::is_todo_call(method) {
            return None;
        }
        let recurrence_cfg = self.recurrence_config();
        let (result, old_data, new_data) = {
            let mut source = lock(&self.source);
            let Source::File { loaded, mutated, .. } = &mut *source else {
                return None;
            };
            let old = loaded.file.data.clone();
            let result = call_on_loaded_inner(loaded, &self.config.dir, method, params, &recurrence_cfg, now_ms());
            let new = if result.as_ref().is_ok_and(|(_, payload)| payload.is_some()) {
                *mutated = true;
                Some(loaded.file.data.clone())
            } else {
                None
            };
            (result, old, new)
        };
        match result {
            Ok((value, payload)) => {
                if let Some(payload) = payload {
                    self.announce(payload, None);
                }
                if let Some(new_data) = &new_data {
                    self.emit_focus_events(&old_data, new_data);
                    self.env.hooks.notify_sync_change();
                    self.wake_worker();
                }
                Some(Ok(value))
            }
            Err(error) => Some(Err(error)),
        }
    }

    pub fn for_sync(&self) -> Option<(u64, TodosData)> {
        match &*lock(&self.source) {
            Source::File { loaded, .. } => Some((loaded.file.revision, loaded.file.data.clone())),
            _ => None,
        }
    }

    pub fn replace_from_sync(&self, revision: u64, data: TodosData) -> Result<(), String> {
        let (old_data, new_data, payload) = {
            let mut source = lock(&self.source);
            let Source::File { loaded, mutated, .. } = &mut *source else {
                return Err("The todos are not kept in todos.json right now.".into());
            };
            if loaded.file.revision != revision {
                return Err("The todos changed while syncing; trying again later.".into());
            }
            if data == loaded.file.data {
                return Ok(());
            }
            let old = loaded.file.data.clone();
            clock::observe(stamps::all(&data));
            let next = TodosFile {
                revision: loaded.file.revision + 1,
                data,
                ..loaded.file.clone()
            };
            store::save(&self.config.dir.join(FILE_NAME), &next)?;
            *mutated = true;
            let new = next.data.clone();
            let payload = commit_outside_change(loaded, next, Vec::new());
            (old, new, payload)
        };
        self.announce(payload, None);
        self.emit_focus_events(&old_data, &new_data);
        self.wake_worker();
        Ok(())
    }

    pub fn wake_worker(&self) {
        let mut worker = lock(&self.worker);
        worker.rung = true;
        drop(worker);
        self.worker_bell.notify_all();
    }

    pub fn worker_running(&self) -> bool {
        self.worker_alive.load(Ordering::SeqCst)
    }

    pub fn settings_changed(&self, keys: &BTreeSet<&'static str>) {
        if keys.contains(SETTINGS_KEY) || keys.contains(TODO_PREFS_KEY) || keys.contains(TODO_SAVE_DIRECTORY_KEY) {
            self.wake_worker();
        }
    }

    pub(crate) fn claim_worker_start(&self, plugin_id: &str) -> Option<u64> {
        let mut worker = lock(&self.worker);
        if !self.env.hooks.is_feature_enabled(plugin_id) {
            return None;
        }
        worker.desired = true;
        worker.rung = true;
        if worker.running {
            drop(worker);
            self.worker_bell.notify_all();
            return None;
        }
        worker.generation = worker.generation.wrapping_add(1);
        let generation = worker.generation;
        worker.running = true;
        self.worker_alive.store(true, Ordering::SeqCst);
        Some(generation)
    }

    pub(crate) fn request_worker_stop(&self) -> bool {
        let mut worker = lock(&self.worker);
        worker.desired = false;
        worker.rung = true;
        let running = worker.running;
        drop(worker);
        self.worker_bell.notify_all();
        running
    }

    pub(crate) fn mark_worker_stopped(&self, generation: u64) {
        let mut worker = lock(&self.worker);
        if worker.generation == generation {
            worker.running = false;
            self.worker_alive.store(false, Ordering::SeqCst);
        }
        drop(worker);
        self.worker_bell.notify_all();
    }

    pub(crate) fn begin_worker_iteration(&self) -> bool {
        let mut worker = lock(&self.worker);
        worker.rung = false;
        worker.desired
    }

    pub(crate) fn finish_worker_if_stopped(&self, generation: u64, plugin_id: &str) -> bool {
        let mut worker = lock(&self.worker);
        if worker.desired && self.env.hooks.is_feature_enabled(plugin_id) {
            return false;
        }
        if worker.generation == generation {
            worker.running = false;
            self.worker_alive.store(false, Ordering::SeqCst);
        }
        drop(worker);
        self.worker_bell.notify_all();
        true
    }

    pub(crate) fn wait_worker_signal(&self, wait: Duration) {
        let worker = lock(&self.worker);
        drop(
            self.worker_bell
                .wait_timeout_while(worker, wait, |worker| !worker.rung && worker.desired)
                .unwrap_or_else(PoisonError::into_inner),
        );
    }

    fn announce(&self, payload: Value, caller: Option<&str>) {
        let host_notice = host_notice(&payload);
        self.env.events.send(
            Target::Group {
                name: EVENT_GROUP,
                exclude: caller.map(str::to_owned),
            },
            CHANGED_EVENT,
            payload,
        );
        if let Some(notice) = host_notice {
            self.env.events.send(Target::PluginHost, CHANGED_HOST_EVENT, notice);
        }
    }

    fn emit_focus_events(&self, old: &TodosData, new: &TodosData) {
        let events = focus::detect_focus_events(old, new);
        if events.is_empty() {
            return;
        }
        let prefs = TodoPrefs::from_raw(self.env.settings.text(TODO_PREFS_KEY).as_deref());
        for event in events {
            match event {
                FocusEvent::Start { todo_id } => {
                    if prefs.focus_timer_enabled {
                        self.env.events.send(
                            Target::PluginHost,
                            FOCUS_HOST_EVENT,
                            json!({
                                "action": "start",
                                "todoId": todo_id,
                                "minutes": prefs.focus_timer_minutes
                            }),
                        );
                    }
                }
                FocusEvent::Stop { todo_id, reason } => {
                    self.env.events.send(
                        Target::PluginHost,
                        FOCUS_HOST_EVENT,
                        json!({
                            "action": "stop",
                            "todoId": todo_id,
                            "reason": reason
                        }),
                    );
                }
            }
        }
    }
}

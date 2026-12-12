use std::{
    collections::HashMap,
    sync::{Condvar, Mutex, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant},
};

use tauri::{webview::PlatformWebview, AppHandle, Manager, Runtime, Webview, WebviewWindow};

use crate::win32::{webview_memory, webview_suspend};

const ENV_FLAG: &str = "FUYU_WEBVIEW_LOW_MEMORY";
const ENV_SUSPEND_FLAG: &str = "FUYU_WEBVIEW_SUSPEND";
const SUSPEND_AFTER_HIDDEN: Duration = Duration::from_secs(180);
const SUSPEND_AFTER_HIDDEN_AUXILIARY: Duration = Duration::from_secs(30);
const SUSPEND_DEFER_INTERVAL: Duration = Duration::from_secs(180);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SuspendPhase {
    Active,
    Suspending(u64),
    Suspended(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WindowSuspend {
    generation: u64,
    hidden: bool,
    phase: SuspendPhase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BeginSuspend {
    Skip,
    Defer,
    Suspend,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FinishSuspend {
    Committed,
    Cleared,
    ResumeNow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WakeOutcome {
    needs_resume: bool,
    reschedule_generation: Option<u64>,
}

#[derive(Default)]
struct SuspendTracker {
    windows: HashMap<String, WindowSuspend>,
}

impl SuspendTracker {
    fn mark_hidden(&mut self, label: &str) -> u64 {
        let entry = self.windows.entry(label.to_string()).or_insert(WindowSuspend {
            generation: 0,
            hidden: false,
            phase: SuspendPhase::Active,
        });
        entry.hidden = true;
        entry.generation = entry.generation.wrapping_add(1);
        entry.generation
    }

    fn begin_suspend(
        &mut self,
        label: &str,
        generation: u64,
        window_visible: bool,
        other_windows_visible: bool,
    ) -> BeginSuspend {
        let Some(entry) = self.windows.get_mut(label) else {
            return BeginSuspend::Skip;
        };
        if !entry.hidden || entry.generation != generation || window_visible {
            return BeginSuspend::Skip;
        }
        if !matches!(entry.phase, SuspendPhase::Active) {
            return BeginSuspend::Skip;
        }
        if other_windows_visible {
            return BeginSuspend::Defer;
        }
        entry.phase = SuspendPhase::Suspending(generation);
        BeginSuspend::Suspend
    }

    fn finish_suspend(&mut self, label: &str, generation: u64, succeeded: bool) -> FinishSuspend {
        let Some(entry) = self.windows.get_mut(label) else {
            return if succeeded { FinishSuspend::ResumeNow } else { FinishSuspend::Cleared };
        };
        if !succeeded {
            if entry.phase == SuspendPhase::Suspending(generation) {
                entry.phase = SuspendPhase::Active;
            }
            return FinishSuspend::Cleared;
        }
        if entry.hidden && entry.generation == generation && entry.phase == SuspendPhase::Suspending(generation) {
            entry.phase = SuspendPhase::Suspended(generation);
            FinishSuspend::Committed
        } else {
            if entry.phase == SuspendPhase::Suspending(generation) {
                entry.phase = SuspendPhase::Active;
            }
            FinishSuspend::ResumeNow
        }
    }

    fn mark_showing(&mut self, label: &str) -> bool {
        let Some(entry) = self.windows.get_mut(label) else {
            return false;
        };
        entry.hidden = false;
        entry.generation = entry.generation.wrapping_add(1);
        let needs_resume = !matches!(entry.phase, SuspendPhase::Active);
        entry.phase = SuspendPhase::Active;
        needs_resume
    }

    fn wake_while_hidden(&mut self, label: &str) -> WakeOutcome {
        let Some(entry) = self.windows.get_mut(label) else {
            return WakeOutcome { needs_resume: false, reschedule_generation: None };
        };
        if !entry.hidden && matches!(entry.phase, SuspendPhase::Active) {
            return WakeOutcome { needs_resume: false, reschedule_generation: None };
        }
        entry.generation = entry.generation.wrapping_add(1);
        let needs_resume = !matches!(entry.phase, SuspendPhase::Active);
        entry.phase = SuspendPhase::Active;
        WakeOutcome {
            needs_resume,
            reschedule_generation: entry.hidden.then_some(entry.generation),
        }
    }

    fn forget(&mut self, label: &str) {
        self.windows.remove(label);
    }

    fn pending_hidden_except(&self, exclude: &str) -> Vec<(String, u64)> {
        self.windows
            .iter()
            .filter(|(label, entry)| {
                label.as_str() != exclude && entry.hidden && matches!(entry.phase, SuspendPhase::Active)
            })
            .map(|(label, entry)| (label.clone(), entry.generation))
            .collect()
    }
}

struct ScheduledSuspend {
    app: AppHandle,
    generation: u64,
    deadline: Instant,
}

fn tracker() -> &'static Mutex<SuspendTracker> {
    static TRACKER: OnceLock<Mutex<SuspendTracker>> = OnceLock::new();
    TRACKER.get_or_init(Mutex::default)
}

fn scheduler() -> &'static (Mutex<HashMap<String, ScheduledSuspend>>, Condvar) {
    static SCHEDULER: OnceLock<(Mutex<HashMap<String, ScheduledSuspend>>, Condvar)> = OnceLock::new();
    SCHEDULER.get_or_init(|| (Mutex::new(HashMap::new()), Condvar::new()))
}

fn ensure_scheduler_thread() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let _ = thread::Builder::new().name("webview-suspend".into()).spawn(scheduler_loop);
    });
}

fn scheduler_loop() {
    let (lock, condvar) = scheduler();
    loop {
        let due: Vec<(String, AppHandle, u64)> = {
            let mut scheduled = lock.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                let Some(nearest) = scheduled.values().map(|item| item.deadline).min() else {
                    scheduled = condvar.wait(scheduled).unwrap_or_else(PoisonError::into_inner);
                    continue;
                };
                let now = Instant::now();
                if now < nearest {
                    let (next, _) = condvar
                        .wait_timeout(scheduled, nearest.saturating_duration_since(now))
                        .unwrap_or_else(PoisonError::into_inner);
                    scheduled = next;
                    continue;
                }
                let ready_labels: Vec<String> = scheduled
                    .iter()
                    .filter(|(_, item)| item.deadline <= now)
                    .map(|(label, _)| label.clone())
                    .collect();
                let mut expired = Vec::with_capacity(ready_labels.len());
                for label in ready_labels {
                    if let Some(item) = scheduled.remove(&label) {
                        expired.push((label, item.app, item.generation));
                    }
                }
                break expired;
            }
        };
        for (label, app, generation) in due {
            let handle = app.clone();
            if let Err(error) = app.run_on_main_thread(move || attempt_suspend(&handle, &label, generation)) {
                eprintln!("webview suspend queue: {error}");
            }
        }
    }
}

fn suspend_delay_for(label: &str) -> Duration {
    if label == crate::island::WINDOW_LABEL {
        SUSPEND_AFTER_HIDDEN
    } else {
        SUSPEND_AFTER_HIDDEN_AUXILIARY
    }
}

fn schedule_suspend_after(app: &AppHandle, label: &str, generation: u64, delay: Duration) {
    ensure_scheduler_thread();
    let (lock, condvar) = scheduler();
    let mut scheduled = lock.lock().unwrap_or_else(PoisonError::into_inner);
    scheduled.insert(
        label.to_string(),
        ScheduledSuspend {
            app: app.clone(),
            generation,
            deadline: Instant::now() + delay,
        },
    );
    condvar.notify_one();
}

fn cancel_scheduled(label: &str) {
    let (lock, _) = scheduler();
    lock.lock().unwrap_or_else(PoisonError::into_inner).remove(label);
}

fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| flag_on(std::env::var(ENV_FLAG).ok().as_deref()))
}

fn suspend_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| flag_on(std::env::var(ENV_SUSPEND_FLAG).ok().as_deref()))
}

fn flag_on(value: Option<&str>) -> bool {
    !value.is_some_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off"))
}

fn is_target(label: &str) -> bool {
    label == crate::translation::WINDOW_LABEL
        || label == crate::clipboard_history::POPUP_WINDOW_LABEL
        || label.starts_with(crate::plugin_kernel::plugin_windows::WINDOW_PREFIX)
        || crate::side_dock::is_window_label(label)
}

fn has_other_visible_window(app: &AppHandle, label: &str) -> bool {
    app.webview_windows()
        .into_iter()
        .any(|(other_label, window)| other_label != label && window.is_visible().unwrap_or(false))
}

fn attempt_suspend(app: &AppHandle, label: &str, generation: u64) {
    let Some(window) = app.get_webview_window(label) else {
        forget(label);
        return;
    };
    let window_visible = window.is_visible().unwrap_or(true);
    let other_visible = has_other_visible_window(app, label);
    let decision = tracker()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .begin_suspend(label, generation, window_visible, other_visible);
    match decision {
        BeginSuspend::Skip => {}
        BeginSuspend::Defer => schedule_suspend_after(app, label, generation, SUSPEND_DEFER_INTERVAL),
        BeginSuspend::Suspend => {
            let app_done = app.clone();
            let app_err = app.clone();
            let label_done = label.to_string();
            let label_err = label.to_string();
            let submitted = window.with_webview(move |platform| {
                let result = webview_suspend::try_suspend(&platform.controller(), move |outcome| {
                    finish_suspend_attempt(&app_done, &label_done, generation, outcome);
                });
                if let Err(error) = result {
                    finish_suspend_attempt(&app_err, &label_err, generation, Err(error));
                }
            });
            if let Err(error) = submitted {
                finish_suspend_attempt(app, label, generation, Err(error.to_string()));
            }
        }
    }
}

fn finish_suspend_attempt(app: &AppHandle, label: &str, generation: u64, result: Result<(), String>) {
    let action = tracker()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .finish_suspend(label, generation, result.is_ok());
    match action {
        FinishSuspend::Committed => {}
        FinishSuspend::Cleared => {
            if let Err(error) = result {
                eprintln!("webview suspend for {label}: {error}");
            }
        }
        FinishSuspend::ResumeNow => {
            if let Some(window) = app.get_webview_window(label) {
                resume_window(&window);
            }
        }
    }
}

fn resume_window<R: Runtime>(window: &WebviewWindow<R>) {
    let label = window.label().to_string();
    let restore_level = enabled();
    report(window.with_webview(move |platform| {
        if let Err(error) = webview_suspend::resume(&platform.controller()) {
            eprintln!("webview resume for {label}: {error}");
        }
        if restore_level {
            if let Err(error) = webview_memory::set_low(&platform.controller(), false) {
                eprintln!("webview memory level for {label}: {error}");
            }
        }
    }));
}

pub(crate) fn hidden<R: Runtime>(window: &WebviewWindow<R>) {
    if enabled() {
        report(window.with_webview(set_level(window.label(), true)));
    }
}

pub(crate) fn hidden_auxiliary(window: &WebviewWindow) {
    hidden(window);
    if !suspend_enabled() {
        return;
    }
    let generation = tracker()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .mark_hidden(window.label());
    schedule_suspend_after(
        window.app_handle(),
        window.label(),
        generation,
        SUSPEND_AFTER_HIDDEN_AUXILIARY,
    );
}

pub(crate) fn hidden_island(window: &WebviewWindow) {
    hidden(window);
    if !suspend_enabled() {
        return;
    }
    let (generation, auxiliaries) = {
        let mut guard = tracker().lock().unwrap_or_else(PoisonError::into_inner);
        let generation = guard.mark_hidden(window.label());
        let auxiliaries = guard.pending_hidden_except(window.label());
        (generation, auxiliaries)
    };
    schedule_suspend_after(window.app_handle(), window.label(), generation, SUSPEND_AFTER_HIDDEN);
    for (label, aux_generation) in auxiliaries {
        schedule_suspend_after(
            window.app_handle(),
            &label,
            aux_generation,
            SUSPEND_AFTER_HIDDEN_AUXILIARY,
        );
    }
}

pub(crate) fn showing<R: Runtime>(window: &WebviewWindow<R>) {
    cancel_scheduled(window.label());
    let _ = tracker()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .mark_showing(window.label());
    resume_window(window);
}

pub(crate) fn wake(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        wake_window(&window);
    }
}

pub(crate) fn wake_window(window: &WebviewWindow) {
    let outcome = tracker()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .wake_while_hidden(window.label());
    if let Some(generation) = outcome.reschedule_generation {
        schedule_suspend_after(
            window.app_handle(),
            window.label(),
            generation,
            suspend_delay_for(window.label()),
        );
    }
    if outcome.needs_resume {
        resume_window(window);
    }
}

pub(crate) fn forget(label: &str) {
    cancel_scheduled(label);
    tracker().lock().unwrap_or_else(PoisonError::into_inner).forget(label);
}

pub(crate) fn page_loaded<R: Runtime>(webview: &Webview<R>) {
    if enabled() && is_target(webview.label()) && !webview.window().is_visible().unwrap_or(true) {
        report(webview.with_webview(set_level(webview.label(), true)));
    }
}

fn set_level(label: &str, low: bool) -> impl FnOnce(PlatformWebview) + Send + 'static {
    let label = label.to_string();
    move |platform| {
        if let Err(error) = webview_memory::set_low(&platform.controller(), low) {
            eprintln!("webview memory level for {label}: {error}");
        }
    }
}

fn report(result: tauri::Result<()>) {
    if let Err(error) = result {
        eprintln!("webview memory level: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::{
        flag_on, is_target, suspend_delay_for, BeginSuspend, FinishSuspend, SuspendTracker, WakeOutcome,
        SUSPEND_AFTER_HIDDEN, SUSPEND_AFTER_HIDDEN_AUXILIARY,
    };

    #[test]
    fn enabled_by_default_unless_explicitly_disabled() {
        assert!(flag_on(None));
        assert!(flag_on(Some("")));
        assert!(flag_on(Some("1")));
        assert!(flag_on(Some(" 1 ")));
        assert!(flag_on(Some("true")));
        assert!(!flag_on(Some("0")));
        assert!(!flag_on(Some(" 0 ")));
        assert!(!flag_on(Some("false")));
        assert!(!flag_on(Some("OFF")));
    }

    #[test]
    fn hidden_window_suspends_once_and_resumes_once_when_shown() {
        let mut tracker = SuspendTracker::default();
        let gen1 = tracker.mark_hidden("main");
        assert_eq!(tracker.begin_suspend("main", gen1, false, false), BeginSuspend::Suspend);
        assert_eq!(tracker.begin_suspend("main", gen1, false, false), BeginSuspend::Skip);
        assert_eq!(tracker.finish_suspend("main", gen1, true), FinishSuspend::Committed);
        assert_eq!(tracker.begin_suspend("main", gen1, false, false), BeginSuspend::Skip);

        assert!(tracker.mark_showing("main"));
        assert!(!tracker.mark_showing("main"));
        assert_eq!(tracker.begin_suspend("main", gen1, false, false), BeginSuspend::Skip);
    }

    #[test]
    fn showing_or_rehiding_invalidates_older_suspend_generation() {
        let mut tracker = SuspendTracker::default();
        let gen1 = tracker.mark_hidden("main");
        assert!(!tracker.mark_showing("main"));
        assert_eq!(tracker.begin_suspend("main", gen1, false, false), BeginSuspend::Skip);

        let gen2 = tracker.mark_hidden("main");
        assert_ne!(gen1, gen2);
        assert_eq!(tracker.begin_suspend("main", gen1, false, false), BeginSuspend::Skip);
        assert_eq!(tracker.begin_suspend("main", gen2, true, false), BeginSuspend::Skip);
        assert_eq!(tracker.begin_suspend("main", gen2, false, true), BeginSuspend::Defer);
        assert_eq!(tracker.begin_suspend("main", gen2, false, false), BeginSuspend::Suspend);
    }

    #[test]
    fn wake_during_inflight_suspend_requests_immediate_resume_on_completion() {
        let mut tracker = SuspendTracker::default();
        let gen1 = tracker.mark_hidden("main");
        assert_eq!(tracker.begin_suspend("main", gen1, false, false), BeginSuspend::Suspend);

        assert!(tracker.mark_showing("main"));
        assert_eq!(tracker.finish_suspend("main", gen1, true), FinishSuspend::ResumeNow);

        let gen2 = tracker.mark_hidden("main");
        assert_eq!(tracker.begin_suspend("main", gen2, false, false), BeginSuspend::Suspend);
        let woken = tracker.wake_while_hidden("main");
        assert!(woken.needs_resume);
        assert!(woken.reschedule_generation.is_some_and(|next| next != gen2));
        assert_eq!(tracker.finish_suspend("main", gen2, true), FinishSuspend::ResumeNow);
    }

    #[test]
    fn failed_suspend_only_clears_matching_generation_and_hidden_wake_reschedules() {
        let mut tracker = SuspendTracker::default();
        assert_eq!(
            tracker.wake_while_hidden("main"),
            WakeOutcome { needs_resume: false, reschedule_generation: None }
        );
        let gen1 = tracker.mark_hidden("main");
        assert_eq!(tracker.begin_suspend("main", gen1, false, false), BeginSuspend::Suspend);
        assert_eq!(tracker.finish_suspend("main", gen1, false), FinishSuspend::Cleared);
        assert_eq!(tracker.begin_suspend("main", gen1, false, false), BeginSuspend::Suspend);
        assert_eq!(tracker.finish_suspend("main", gen1, true), FinishSuspend::Committed);

        let woken = tracker.wake_while_hidden("main");
        let gen2 = woken.reschedule_generation.unwrap();
        assert!(woken.needs_resume);
        assert_eq!(tracker.begin_suspend("main", gen1, false, false), BeginSuspend::Skip);
        assert_eq!(tracker.begin_suspend("main", gen2, false, false), BeginSuspend::Suspend);

        tracker.forget("main");
        assert_eq!(tracker.begin_suspend("main", gen2, false, false), BeginSuspend::Skip);
        assert_eq!(tracker.finish_suspend("main", gen2, true), FinishSuspend::ResumeNow);
    }

    #[test]
    fn auxiliary_and_plugin_windows_use_shorter_suspend_delay_and_rearm_when_island_hides() {
        assert!(is_target("translation"));
        assert!(is_target("clipboard"));
        assert!(is_target("plugin-window-1"));
        assert!(is_target("side-left"));
        assert!(is_target("side-right"));
        assert!(!is_target("main"));
        assert!(!is_target("settings"));
        assert_eq!(suspend_delay_for("main"), SUSPEND_AFTER_HIDDEN);
        assert_eq!(suspend_delay_for("plugin-window-1"), SUSPEND_AFTER_HIDDEN_AUXILIARY);
        assert_eq!(suspend_delay_for("translation"), SUSPEND_AFTER_HIDDEN_AUXILIARY);

        let mut tracker = SuspendTracker::default();
        let plugin_gen = tracker.mark_hidden("plugin-window-1");
        let clip_gen = tracker.mark_hidden("clipboard");
        let _ = tracker.mark_hidden("main");
        assert_eq!(tracker.begin_suspend("clipboard", clip_gen, false, false), BeginSuspend::Suspend);
        assert_eq!(tracker.finish_suspend("clipboard", clip_gen, true), FinishSuspend::Committed);

        let pending = tracker.pending_hidden_except("main");
        assert_eq!(pending, vec![("plugin-window-1".to_string(), plugin_gen)]);
    }
}

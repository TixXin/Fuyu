use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, MutexGuard, OnceLock},
    time::{Duration, Instant},
};

use tauri::{Manager, Runtime, Webview, WindowEvent};

use crate::{
    home_dir::panic_log::{self, append_capped, now_text},
    macos::webview_crash,
};

pub(crate) const FILE_NAME: &str = fuyu_kernel::home_dir::WEBVIEW_CRASH_LOG;
const LIMIT_WINDOW: Duration = Duration::from_secs(60);
const MAX_RELOADS: usize = 3;

#[derive(Default)]
struct State {
    watched: HashMap<String, usize>,
    crashes: HashMap<String, VecDeque<Instant>>,
}

fn state() -> MutexGuard<'static, State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(Mutex::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn gpu_unstable() -> bool {
    false
}

pub(crate) fn attach<R: Runtime>(webview: &Webview<R>) {
    panic_log::install();
    let label = webview.label().to_string();
    let window = webview.window();
    let app = webview.app_handle().clone();
    let result = webview.with_webview(move |platform| {
        let view = platform.inner();
        let id = view as usize;
        if id == 0 || !mark_watched(&mut state().watched, &label, id) {
            return;
        }
        let forget_label = label.clone();
        let forget_app = app.clone();
        window.on_window_event(move |event| {
            if let WindowEvent::Destroyed = event {
                state().watched.remove(&forget_label);
                let _ = forget_app.run_on_main_thread(move || webview_crash::forget(id));
            }
        });
        let crashed = label.clone();
        let watching = webview_crash::watch(view, move || {
            crate::island::entry::page_gone(&crashed);
            let reload = record_crash(&mut state().crashes, &crashed, Instant::now());
            if let Ok(home) = crate::home_dir::fuyu_home(app.path()) {
                append_capped(
                    &home.join(FILE_NAME),
                    &log_line(&now_text(), env!("CARGO_PKG_VERSION"), &crashed, reload),
                );
            }
            reload
        });
        if let Err(error) = watching {
            state().watched.remove(&label);
            eprintln!("crash recovery for {label}: {error}");
        }
    });
    if let Err(error) = result {
        eprintln!("crash recovery: {error}");
    }
}

fn mark_watched(watched: &mut HashMap<String, usize>, label: &str, identity: usize) -> bool {
    watched.insert(label.to_string(), identity) != Some(identity)
}

fn record_crash(crashes: &mut HashMap<String, VecDeque<Instant>>, label: &str, now: Instant) -> bool {
    let recent = crashes.entry(label.to_string()).or_default();
    recent.retain(|at| now.saturating_duration_since(*at) < LIMIT_WINDOW);
    recent.push_back(now);
    recent.len() <= MAX_RELOADS
}

fn log_line(time: &str, version: &str, label: &str, reload: bool) -> String {
    let action = if reload { "reloaded" } else { "gave-up" };
    format!("{time} v{version} {label} web-content-process-terminated reason=terminated exit=- {action}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reloads_three_times_a_minute_then_gives_up() {
        let mut crashes = HashMap::new();
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        assert!(record_crash(&mut crashes, "main", at(0)));
        assert!(record_crash(&mut crashes, "main", at(10)));
        assert!(record_crash(&mut crashes, "main", at(20)));
        assert!(!record_crash(&mut crashes, "main", at(30)));
        assert!(record_crash(&mut crashes, "settings", at(30)));
        assert!(record_crash(&mut crashes, "main", at(85)));
    }

    #[test]
    fn watches_each_webview_once_and_again_after_it_is_replaced() {
        let mut watched = HashMap::new();
        assert!(mark_watched(&mut watched, "settings", 1));
        assert!(!mark_watched(&mut watched, "settings", 1));
        assert!(mark_watched(&mut watched, "settings", 2));
        assert!(mark_watched(&mut watched, "pin-1", 2));
    }

    #[test]
    fn log_line_matches_cross_platform_webview_crash_format() {
        assert_eq!(
            log_line("2026-12-07 10:00:00+08:00", "0.3.16-beta.10", "main", true),
            "2026-12-07 10:00:00+08:00 v0.3.16-beta.10 main web-content-process-terminated reason=terminated exit=- reloaded\n"
        );
        assert_eq!(
            log_line("t", "1.0.0", "settings", false),
            "t v1.0.0 settings web-content-process-terminated reason=terminated exit=- gave-up\n"
        );
    }
}

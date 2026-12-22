use std::{
    collections::{HashSet, VecDeque},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use super::WINDOW_LABEL;

const OPENABLE: [(&str, &[&str]); 4] = [
    ("island-open-plugin-page", &["settings"]),
    ("message-sample-requested", &["settings"]),
    ("agent-test-notice", &["settings", "onboarding"]),
    ("taskbar-lyrics-request", &["taskbar-lyrics"]),
];
const KEPT_FOR: Duration = Duration::from_secs(30);
const MAX_WAITING: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reveal {
    AsIs,
    Shortcut,
    Prepare,
    Show,
}

struct Waiting {
    event: String,
    payload: Value,
    since: Instant,
}

#[derive(Default)]
struct Inbox {
    listening: HashSet<String>,
    waiting: VecDeque<Waiting>,
}

impl Inbox {
    fn post(&mut self, event: &str, payload: Value, island_present: bool, now: Instant) -> Option<Value> {
        if !island_present {
            self.page_gone();
        }
        if self.listening.contains(event) {
            return Some(payload);
        }
        self.drop_stale(now);
        if self.waiting.len() >= MAX_WAITING {
            self.waiting.pop_front();
        }
        self.waiting.push_back(Waiting { event: event.to_owned(), payload, since: now });
        None
    }

    fn listen(&mut self, event: &str, now: Instant) -> Vec<Value> {
        self.drop_stale(now);
        self.listening.insert(event.to_owned());
        let (taken, kept): (VecDeque<_>, VecDeque<_>) = std::mem::take(&mut self.waiting).into_iter().partition(|waiting| waiting.event == event);
        self.waiting = kept;
        taken.into_iter().map(|waiting| waiting.payload).collect()
    }

    fn page_gone(&mut self) {
        self.listening.clear();
    }

    fn drop_stale(&mut self, now: Instant) {
        self.waiting.retain(|waiting| now.saturating_duration_since(waiting.since) < KEPT_FOR);
    }
}

static INBOX: LazyLock<Mutex<Inbox>> = LazyLock::new(Mutex::default);

fn inbox() -> MutexGuard<'static, Inbox> {
    INBOX.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn is_open(app: &AppHandle) -> bool {
    app.get_webview_window(WINDOW_LABEL).is_some()
}

pub(crate) fn open<S: Serialize>(app: &AppHandle, reveal: Reveal, event: &str, payload: S) -> Result<(), String> {
    let payload = serde_json::to_value(payload).map_err(|error| error.to_string())?;
    if !is_open(app) {
        inbox().post(event, payload, false, Instant::now());
        super::lifecycle::open_later(app, reveal);
        return Ok(());
    }
    match reveal {
        Reveal::AsIs => {}
        Reveal::Shortcut => super::reveal_for_shortcut(app),
        Reveal::Prepare => super::prepare_for_shortcut(app),
        Reveal::Show => {
            let _ = super::show_island(app);
        }
    }
    crate::webview_memory::wake(app, WINDOW_LABEL);
    let Some(payload) = inbox().post(event, payload, true, Instant::now()) else {
        return Ok(());
    };
    app.emit_to(WINDOW_LABEL, event, payload).map_err(|error| error.to_string())
}

pub(crate) fn tell<S: Serialize + Clone>(app: &AppHandle, event: &str, payload: S) -> tauri::Result<()> {
    app.emit_to(WINDOW_LABEL, event, payload)
}

pub(crate) fn page_gone(label: &str) {
    if label == WINDOW_LABEL {
        inbox().page_gone();
        crate::voice_input::quick_ask_gone();
    }
}

fn may_open(window: &str, event: &str) -> bool {
    OPENABLE.iter().any(|(openable, windows)| *openable == event && windows.contains(&window))
}

#[tauri::command]
pub async fn open_island_entry(window: WebviewWindow, event: String, payload: Value) -> Result<bool, String> {
    if !may_open(window.label(), &event) {
        return Err(format!("{} cannot open the island for {event}", window.label()));
    }
    let app = window.app_handle();
    let was_open = is_open(app);
    open(app, Reveal::AsIs, &event, payload)?;
    Ok(was_open)
}

#[tauri::command]
pub async fn take_island_entries(window: WebviewWindow, event: String) -> Vec<Value> {
    if window.label() != WINDOW_LABEL {
        return Vec::new();
    }
    inbox().listen(&event, Instant::now())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use serde_json::json;

    use fuyu_kernel::voice_input::session::{self, Purpose, TogglePlan};

    use super::{may_open, page_gone, Inbox, KEPT_FOR, MAX_WAITING, WINDOW_LABEL};

    #[test]
    fn a_quick_ask_recording_does_not_outlive_the_island_the_user_sees() {
        let starts = |purpose| matches!(session::begin_toggle(purpose), TogglePlan::Start(_));
        for leave in [(|| page_gone(WINDOW_LABEL)) as fn(), crate::island::note_hidden_by_user] {
            assert!(starts(Some(Purpose::Ask)));
            page_gone("settings");
            let kept = !starts(Some(Purpose::Ask));
            leave();
            let freed = starts(None);
            leave();
            let shortcut_kept = !starts(None);
            session::cancel(None, None);
            assert!(kept, "another window's page ended the quick ask recording");
            assert!(freed, "the quick ask recording went on without its page");
            assert!(shortcut_kept, "a recording started with the shortcut was ended");
        }
    }

    #[test]
    fn each_request_only_comes_from_the_window_that_offers_it() {
        assert!(may_open("settings", "island-open-plugin-page") && may_open("onboarding", "agent-test-notice") && may_open("taskbar-lyrics", "taskbar-lyrics-request"));
        assert!(!may_open("plugin-window-1", "island-open-plugin-page"));
        assert!(!may_open("taskbar-lyrics", "island-open-plugin-page"));
        assert!(!may_open("settings", "island-plugin-request"));
    }

    #[test]
    fn an_entry_waits_until_the_page_listens_and_is_handed_over_once() {
        let (mut inbox, now) = (Inbox::default(), Instant::now());
        assert_eq!(inbox.post("open-page", json!("todo"), true, now), None);
        assert_eq!(inbox.post("quick-add", json!(null), true, now), None);
        assert_eq!(inbox.listen("open-page", now), vec![json!("todo")]);
        assert!(inbox.listen("open-page", now).is_empty());
        assert_eq!(inbox.post("open-page", json!("notes"), true, now), Some(json!("notes")));
        assert_eq!(inbox.listen("quick-add", now), vec![json!(null)]);
    }

    #[test]
    fn a_gone_or_reloaded_page_has_to_listen_again() {
        let (mut inbox, now) = (Inbox::default(), Instant::now());
        inbox.listen("open-page", now);
        assert_eq!(inbox.post("open-page", json!("todo"), false, now), None);
        assert_eq!(inbox.listen("open-page", now), vec![json!("todo")]);
        inbox.page_gone();
        assert_eq!(inbox.post("open-page", json!("notes"), true, now), None);
        assert_eq!(inbox.listen("open-page", now), vec![json!("notes")]);
    }

    #[test]
    fn what_nobody_takes_expires_and_the_queue_stays_short() {
        let (mut inbox, now) = (Inbox::default(), Instant::now());
        inbox.post("open-page", json!("todo"), true, now);
        assert!(inbox.listen("open-page", now + KEPT_FOR + Duration::from_secs(1)).is_empty());
        inbox.page_gone();
        for index in 0..MAX_WAITING + 3 {
            inbox.post("open-page", json!(index), true, now);
        }
        let taken = inbox.listen("open-page", now);
        assert_eq!(taken.len(), MAX_WAITING);
        assert_eq!(taken.first(), Some(&json!(3)));
    }
}

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows::Win32::Foundation::HWND;

use super::account::Names;
use super::instances::{Instances, Look, Running};
use super::main_window::{process_window, running_wechats};
use super::reader::{Flash, Listing};
use super::source::{installed_executable, ReminderSignal, ShellMatcher};
use super::{chats, now_ms, publish, shell_hub, update, ChatMessage, ReminderService};
use crate::plugin_kernel::worker::Stop;
use crate::user_error::UserError;
use crate::win32;

const SCAN: Duration = Duration::from_secs(2);
const RESCAN: Duration = Duration::from_millis(500);
const NAVIGATION: [&str; 14] = [
    "微信", "通讯录", "收藏", "聊天文件", "朋友圈", "视频号", "看一看", "搜一搜", "小程序面板", "手机", "设置及其他",
    "Chats", "Contacts", "Favorites",
];

fn keep_button(service: &ReminderService, windows: &[(u32, HWND)]) {
    let on = service.state.lock().is_ok_and(|state| {
        let snapshot = &state.snapshot;
        snapshot.enabled && snapshot.expose_ui && snapshot.hide_taskbar_button
    });
    if let Ok(mut button) = service.button.lock() {
        button.tick(on, windows);
    }
}

fn keep_gate(service: &ReminderService, windows: &[(u32, HWND)]) -> Vec<u32> {
    let on = service
        .state
        .lock()
        .is_ok_and(|state| state.snapshot.enabled && state.snapshot.expose_ui);
    let Ok(mut gate) = service.gate.lock() else {
        return Vec::new();
    };
    let before = gate.exposed();
    let handles: Vec<HWND> = windows.iter().map(|(_, window)| *window).collect();
    if !gate.tick(on, &handles) {
        return Vec::new();
    }
    let status = gate.status.clone();
    let newly: Vec<u32> = gate
        .exposed()
        .into_iter()
        .filter(|process_id| !before.contains(process_id))
        .collect();
    drop(gate);
    let snapshot = service.state.lock().ok().and_then(|mut state| {
        state
            .set_expose_status(status)
            .then(|| state.snapshot.clone())
    });
    if let Some(snapshot) = snapshot {
        publish(service, snapshot);
    }
    newly
}

fn signal(service: &ReminderService, generation: u64, event: ReminderSignal, account: Option<&str>) {
    update(service, |state| state.apply(generation, event, account, now_ms()));
}

fn look(executable: &Path, process_id: u32) -> Listing {
    let Some(window) = process_window(executable, process_id) else {
        return Listing::Unreadable;
    };
    match chats::read(window) {
        Some(rows) => Listing::Rows(rows),
        None if !win32::window::is_visible(window) => Listing::Tray,
        None => Listing::Unreadable,
    }
}

fn connection(service: &ReminderService, generation: u64, error: Option<UserError>) {
    let snapshot = {
        let Ok(mut state) = service.state.lock() else {
            return;
        };
        if !state.snapshot.enabled || state.generation != generation {
            return;
        }
        let status = if error.is_some() {
            "error"
        } else {
            "listening"
        };
        if state.snapshot.status == status && state.snapshot.error == error {
            return;
        }
        state.snapshot.status = status.into();
        state.snapshot.error = error;
        state.snapshot.revision += 1;
        state.snapshot.clone()
    };
    publish(service, snapshot);
}

fn account_name(window: HWND) -> Option<String> {
    win32::uia_list::first_toolbar_button(window, &NAVIGATION)
}

struct Scan {
    windows: Vec<(u32, HWND)>,
    names: Names,
    at: Option<Instant>,
}

impl Scan {
    fn due(&self, now: Instant, unknown: bool) -> bool {
        let wait = if unknown { RESCAN } else { SCAN };
        self.at.is_none_or(|at| now >= at + wait)
    }

    fn run(&mut self, executable: &Path, now: Instant) -> Vec<Running> {
        self.at = Some(now);
        self.windows = running_wechats(executable);
        let processes: Vec<u32> = self.windows.iter().map(|(id, _)| *id).collect();
        let windows = self.windows.clone();
        self.names.label(&processes, now, |process_id| {
            windows
                .iter()
                .find(|(id, _)| *id == process_id)
                .and_then(|(_, window)| account_name(*window))
        })
    }
}

fn record(service: &ReminderService, running: Vec<Running>) {
    let count = running.len();
    if let Ok(mut accounts) = service.accounts.lock() {
        *accounts = running;
    }
    update(service, |state| state.set_accounts(count));
}

fn deliver(service: &ReminderService, generation: u64, account: Option<String>, flash: Flash) {
    let filter = service
        .state
        .lock()
        .map(|state| state.contact_filter.clone())
        .unwrap_or_default();
    match flash {
        Flash::Plain(reason) => {
            if !filter.allows_plain() {
                return;
            }
            update(service, |state| {
                state.remind(generation, now_ms(), reason, account)
            });
        }
        Flash::Messages(fresh) => {
            let at = now_ms();
            for (index, chat) in fresh
                .into_iter()
                .filter(|chat| filter.matches_session(&chat.contact, chat.mentioned))
                .enumerate()
            {
                let message = ChatMessage {
                    chat: chat.key,
                    contact: chat.contact,
                    preview: chat.preview,
                    unread: chat.unread,
                    at: at + index as u64,
                    account: account.clone(),
                };
                update(service, |state| state.receive(generation, message));
            }
        }
    }
}

fn subscribe(
    events: Arc<Mutex<Vec<(ReminderSignal, u32)>>>,
) -> Result<(shell_hub::ShellSubscription, PathBuf), UserError> {
    let executable = installed_executable()
        .map_err(shell_hub::source_user_error)?
        .canonicalize()
        .map_err(|error| UserError::new("wechat.verifyPath", "Could not verify the WeChat installation path.").detail(error))?;
    let matcher = ShellMatcher::exact_path(&executable.to_string_lossy());
    let subscription = shell_hub::subscribe_processes(matcher, move |event, process_id| {
        if let Ok(mut pending) = events.lock() {
            pending.push((event, process_id));
        }
    })?;
    Ok((subscription, executable))
}

fn listening(service: &ReminderService, generation: u64) -> bool {
    service
        .state
        .lock()
        .is_ok_and(|state| state.snapshot.enabled && state.generation == generation)
}

fn watch(service: &ReminderService, generation: u64, executable: &Path, events: &Mutex<Vec<(ReminderSignal, u32)>>, stop: &Stop) -> bool {
    let allowed = || service.state.lock().is_ok_and(|state| state.snapshot.expose_ui);
    let looking = executable.to_path_buf();
    let mut instances = Instances::new(
        move |process_id| {
            let executable = looking.clone();
            Box::new(move || look(&executable, process_id)) as Look
        },
        allowed(),
    );
    let mut scan = Scan {
        windows: Vec::new(),
        names: Names::default(),
        at: None,
    };
    loop {
        if !listening(service, generation) {
            keep_gate(service, &scan.windows);
            keep_button(service, &scan.windows);
            record(service, Vec::new());
            return false;
        }
        let batch = events
            .lock()
            .map(|mut pending| std::mem::take(&mut *pending))
            .unwrap_or_default();
        let now = Instant::now();
        let unknown = batch
            .iter()
            .any(|(_, process_id)| *process_id != 0 && !instances.knows(*process_id));
        if scan.due(now, unknown) {
            let running = scan.run(executable, now);
            if instances.sync(&running) {
                record(service, running);
            }
        }
        for process_id in keep_gate(service, &scan.windows) {
            instances.rebaseline(process_id);
        }
        keep_button(service, &scan.windows);
        instances.set_allowed(allowed());
        for (event, process_id) in batch {
            match event {
                ReminderSignal::Attention | ReminderSignal::ActivatedElsewhere => {
                    instances.signal(event, process_id, now);
                }
                ReminderSignal::Activated => {
                    let account = instances.signal(event, process_id, now);
                    signal(service, generation, event, account.as_deref());
                }
                _ => signal(service, generation, event, None),
            }
        }
        for (account, flash) in instances.tick(now) {
            deliver(service, generation, account, flash);
        }
        if stop.wait(Duration::from_millis(50)) {
            return true;
        }
    }
}

pub(super) fn monitor(service: Arc<ReminderService>, stop: &Stop) {
    loop {
        let (enabled, generation) = match service.state.lock() {
            Ok(state) => (state.snapshot.enabled, state.generation),
            Err(_) => return,
        };
        if !enabled {
            if stop.wait(Duration::from_secs(1)) {
                return;
            }
            continue;
        }
        let events = Arc::new(Mutex::new(Vec::new()));
        match subscribe(events.clone()) {
            Ok((_subscription, executable)) => {
                connection(&service, generation, None);
                if watch(&service, generation, &executable, &events, stop) {
                    return;
                }
            }
            Err(error) => {
                connection(&service, generation, Some(error));
                if stop.wait(Duration::from_secs(5)) {
                    return;
                }
            }
        }
    }
}

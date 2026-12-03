use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use super::main_window::main_window;
use super::reader::{ChatReader, Flash, Listing};
use super::source::{installed_executable, ReminderSignal, ShellMatcher};
use super::{chats, now_ms, publish, shell_hub, update, ChatMessage, ReminderService};
use crate::plugin_kernel::worker::Stop;
use crate::user_error::UserError;
use crate::win32;

fn keep_button(service: &ReminderService, executable: &Path) {
    let on = service.state.lock().is_ok_and(|state| {
        let snapshot = &state.snapshot;
        snapshot.enabled && snapshot.expose_ui && snapshot.hide_taskbar_button
    });
    if let Ok(mut button) = service.button.lock() {
        button.tick(on, || main_window(executable));
    }
}

fn keep_gate(service: &ReminderService, executable: &Path) -> bool {
    let on = service
        .state
        .lock()
        .is_ok_and(|state| state.snapshot.enabled && state.snapshot.expose_ui);
    let Ok(mut gate) = service.gate.lock() else {
        return false;
    };
    let was_on = gate.is_on();
    if !gate.tick(on, || main_window(executable)) {
        return false;
    }
    let status = gate.status.clone();
    let now_on = gate.is_on();
    drop(gate);
    let snapshot = service.state.lock().ok().and_then(|mut state| {
        state
            .set_expose_status(status)
            .then(|| state.snapshot.clone())
    });
    if let Some(snapshot) = snapshot {
        publish(service, snapshot);
    }
    now_on && !was_on
}

fn signal(service: &ReminderService, generation: u64, event: ReminderSignal) {
    update(service, |state| state.apply(generation, event, now_ms()));
}

fn look(executable: &Path) -> Listing {
    let Some(window) = main_window(executable) else {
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
        let sink = events.clone();
        let subscription = installed_executable()
            .map_err(shell_hub::source_user_error)
            .and_then(|executable| {
                executable
                    .canonicalize()
                    .map_err(|error| UserError::new("wechat.verifyPath", "Could not verify the WeChat installation path.").detail(error))
            })
            .and_then(|executable| {
                let matcher = ShellMatcher::exact_path(&executable.to_string_lossy());
                shell_hub::subscribe_typed(matcher, move |event| {
                    if let Ok(mut pending) = sink.lock() {
                        pending.push(event);
                    }
                })
                .map(|sub| (sub, executable))
            });
        match subscription {
            Ok((_subscription, executable)) => {
                connection(&service, generation, None);
                let allowed = || service.state.lock().is_ok_and(|state| state.snapshot.expose_ui);
                let mut reader = ChatReader::new(|| look(&executable), allowed());
                loop {
                    if !service
                        .state
                        .lock()
                        .is_ok_and(|state| state.snapshot.enabled && state.generation == generation)
                    {
                        keep_gate(&service, &executable);
                        keep_button(&service, &executable);
                        break;
                    }
                    if keep_gate(&service, &executable) {
                        reader.rebaseline();
                    }
                    keep_button(&service, &executable);
                    reader.set_allowed(allowed());
                    let batch = events
                        .lock()
                        .map(|mut pending| std::mem::take(&mut *pending))
                        .unwrap_or_default();
                    let now = Instant::now();
                    for event in batch {
                        match event {
                            ReminderSignal::Attention => reader.flashed(now),
                            ReminderSignal::ActivatedElsewhere => reader.activated(false, now),
                            ReminderSignal::Activated => {
                                reader.activated(true, now);
                                signal(&service, generation, event);
                            }
                            _ => signal(&service, generation, event),
                        }
                    }
                    match reader.tick(now) {
                        Some(Flash::Plain(reason)) => update(&service, |state| {
                            state.remind(generation, now_ms(), reason)
                        }),
                        Some(Flash::Messages(fresh)) => {
                            let at = now_ms();
                            for (index, chat) in fresh.into_iter().enumerate() {
                                let message = ChatMessage {
                                    chat: chat.key,
                                    contact: chat.contact,
                                    preview: chat.preview,
                                    unread: chat.unread,
                                    at: at + index as u64,
                                };
                                update(&service, |state| state.receive(generation, message));
                            }
                        }
                        None => {}
                    }
                    if stop.wait(Duration::from_millis(50)) {
                        return;
                    }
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

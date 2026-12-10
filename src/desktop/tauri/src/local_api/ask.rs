use serde_json::{json, Value};
use std::{
    sync::{Condvar, LazyLock, Mutex, MutexGuard, PoisonError},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tauri::Emitter;

use super::{
    ask_store::{self, Outcome, Store},
    routes::ApiError,
};
use crate::island;

pub(super) const METHOD: &str = "ask";
pub(super) const EVENT: &str = "local-api-asks";

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| Mutex::new(Store::default()));
static CHANGED: Condvar = Condvar::new();

fn store() -> MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

pub(super) fn reply(outcome: Outcome, name: &str) -> Result<Value, ApiError> {
    match outcome {
        Outcome::Answered { option, text } => Ok(json!({ "status": "answered", "option": option, "text": text })),
        Outcome::Unanswered => Ok(json!({ "status": "unanswered" })),
        Outcome::Declined => Err(ApiError::new(403, format!("The user did not allow {name} to ask questions here."))),
    }
}

pub(super) fn handle(params: &Value) -> Result<Value, ApiError> {
    let question = ask_store::parse(params)?;
    let name = question.name.clone();
    let ask = store().push(question, Instant::now(), now_ms())?;
    changed();
    let outcome = wait(ask.id);
    reply(outcome, &name)
}

fn wait(id: u64) -> Outcome {
    let mut store = store();
    loop {
        if let Some(outcome) = store.take(id) {
            return outcome;
        }
        let Some(deadline) = store.deadline(id) else { return Outcome::Unanswered };
        let now = Instant::now();
        if now >= deadline {
            store.cancel(id);
            drop(store);
            publish();
            return Outcome::Unanswered;
        }
        store = CHANGED.wait_timeout(store, deadline - now).unwrap_or_else(PoisonError::into_inner).0;
    }
}

pub(super) fn answer(id: u64, option: Option<&str>, text: Option<&str>) -> Result<(), String> {
    store().answer(id, option, text)?;
    changed();
    Ok(())
}

pub(super) fn decline(id: u64) -> Result<(), String> {
    store().decline(id)?;
    changed();
    Ok(())
}

pub(super) fn dismiss(id: u64) -> Result<(), String> {
    store().dismiss(id)?;
    changed();
    Ok(())
}

pub(super) fn island_list() -> Value {
    json!({ "asks": store().list() })
}

pub(super) fn clear() {
    if store().clear() {
        changed();
    }
}

fn publish() {
    if let Ok(service) = super::service() {
        let _ = service.app.emit_to(island::WINDOW_LABEL, EVENT, island_list());
    }
}

fn changed() {
    CHANGED.notify_all();
    publish();
}

#[cfg(test)]
pub(super) fn waiting(id: u64) -> bool {
    store().is_waiting(id)
}

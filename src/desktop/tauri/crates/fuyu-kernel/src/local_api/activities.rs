use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Condvar, LazyLock, Mutex, MutexGuard, Once, PoisonError,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use super::{
    activity_parse,
    activity_store::{Origin, Pending, Store},
    routes::ApiError,
};
use crate::events::Target;

pub(super) const PREFIX: &str = "activities.";
pub const EVENT: &str = "local-api-activities";
const MAX_WAITERS: usize = 32;
const DEFAULT_WAIT_SECS: u64 = 60;
const MAX_WAIT_SECS: u64 = 300;

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| Mutex::new(Store::default()));
static CHANGED: Condvar = Condvar::new();
static REAPER_WAKE: Condvar = Condvar::new();
static REAPER: Once = Once::new();
static WAITERS: AtomicUsize = AtomicUsize::new(0);

fn store() -> MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn id_param(params: &Value) -> String {
    params.get("id").and_then(Value::as_str).unwrap_or_default().to_string()
}

fn not_found() -> ApiError {
    ApiError::new(404, "Activity not found.")
}

pub(super) fn handle(method: &str, params: &Value) -> Result<Value, ApiError> {
    match method {
        "activities.list" => Ok(json!({ "activities": store().list(Some(&Origin::LocalApi)) })),
        "activities.put" => put(&Origin::LocalApi, &id_param(params), params.get("activity").unwrap_or(&Value::Null)),
        "activities.remove" => remove(&Origin::LocalApi, &id_param(params)),
        "activities.wait" => {
            let seconds = params.get("timeout").and_then(Value::as_u64).unwrap_or(0);
            let seconds = if seconds == 0 { DEFAULT_WAIT_SECS } else { seconds.min(MAX_WAIT_SECS) };
            wait(&id_param(params), Duration::from_secs(seconds))
        }
        _ => Err(ApiError::new(404, "Unknown path.")),
    }
}

fn put(origin: &Origin, id: &str, params: &Value) -> Result<Value, ApiError> {
    let patch = activity_parse::parse(params)?;
    let (activity, created) = store().put(origin, id, patch, Instant::now(), now_ms())?;
    changed();
    Ok(json!({ "activity": activity, "created": created }))
}

fn remove(origin: &Origin, id: &str) -> Result<Value, ApiError> {
    let removed = store().remove(origin, id).ok_or_else(not_found)?;
    changed();
    Ok(json!({ "removed": true, "state": removed.state }))
}

fn plugin_failure(error: ApiError) -> (&'static str, String) {
    let code = match error.status {
        400 => "bad-params",
        404 => "not-found",
        429 => "limit",
        503 => "not-ready",
        _ => "failed",
    };
    (code, error.message)
}

pub fn plugin_put(plugin: &str, id: &str, params: &Value) -> Result<Value, (&'static str, String)> {
    put(&Origin::Plugin(plugin.to_string()), id, params).map_err(plugin_failure)
}

pub fn plugin_remove(plugin: &str, id: &str) -> Result<Value, (&'static str, String)> {
    remove(&Origin::Plugin(plugin.to_string()), id).map_err(plugin_failure)
}

pub fn plugin_list(plugin: &str) -> Value {
    json!({ "activities": store().list(Some(&Origin::Plugin(plugin.to_string()))) })
}

pub fn clear_plugin(plugin: Option<&str>) {
    let removed = store().clear(|origin| match (origin, plugin) {
        (Origin::Plugin(_), None) => true,
        (Origin::Plugin(owner), Some(plugin)) => owner == plugin,
        (Origin::LocalApi, _) => false,
    });
    if removed {
        changed();
    }
}

struct WaiterSlot;

impl WaiterSlot {
    fn take() -> Result<Self, ApiError> {
        if WAITERS.fetch_add(1, Ordering::SeqCst) >= MAX_WAITERS {
            WAITERS.fetch_sub(1, Ordering::SeqCst);
            return Err(ApiError::new(429, format!("At most {MAX_WAITERS} requests can wait on activities at once.")));
        }
        Ok(Self)
    }
}

impl Drop for WaiterSlot {
    fn drop(&mut self) {
        WAITERS.fetch_sub(1, Ordering::SeqCst);
    }
}

fn wait(id: &str, timeout: Duration) -> Result<Value, ApiError> {
    let _slot = WaiterSlot::take()?;
    let deadline = Instant::now() + timeout;
    let mut waiting = store();
    let turn = waiting.join(&Origin::LocalApi, id).ok_or_else(not_found)?;
    let answer = wait_in_turn(waiting, id, turn, deadline);
    if store().leave(&Origin::LocalApi, id, turn) {
        CHANGED.notify_all();
    }
    Ok(answer)
}

fn wait_in_turn(mut store: MutexGuard<'static, Store>, id: &str, turn: u64, deadline: Instant) -> Value {
    let mut state = String::new();
    loop {
        match store.take_in_turn(&Origin::LocalApi, id, turn) {
            None => return json!({ "event": "ended", "state": state }),
            Some(Pending::Pressed(button)) => return json!({ "event": "pressed", "button": button }),
            Some(Pending::Ended(last)) => return json!({ "event": "ended", "state": last }),
            Some(Pending::Waiting(last)) => state = last,
        }
        let now = Instant::now();
        if now >= deadline {
            return json!({ "event": "timeout", "state": state });
        }
        store = CHANGED.wait_timeout(store, deadline - now).unwrap_or_else(PoisonError::into_inner).0;
    }
}

pub fn press(sender: &str, id: &str, button: &str) -> Result<(), String> {
    let origin = store().press(sender, id, button)?;
    match origin {
        Origin::LocalApi => CHANGED.notify_all(),
        Origin::Plugin(plugin) => crate::plugin_kernel::activities::pressed(super::plugin_host, &plugin, id, button),
    }
    Ok(())
}

pub fn island_list() -> Value {
    let list: Vec<Value> = store()
        .list(None)
        .into_iter()
        .map(|activity| {
            let mut value = json!(activity);
            value["sender"] = Value::String(activity.sender);
            value
        })
        .collect();
    json!({ "activities": list })
}

pub(super) fn clear() {
    store().clear(|origin| *origin == Origin::LocalApi);
    changed();
}

fn publish() {
    if let Ok(service) = super::service() {
        service.env.events.send(Target::Window("main"), EVENT, island_list());
    }
}

fn changed() {
    CHANGED.notify_all();
    start_reaper();
    REAPER_WAKE.notify_all();
    publish();
}

fn start_reaper() {
    REAPER.call_once(|| {
        let spawned = thread::Builder::new().name("local-api-activities".into()).spawn(reap);
        if let Err(error) = spawned {
            eprintln!("could not start the activity cleanup thread: {error}");
        }
    });
}

fn reap() {
    let mut guard = store();
    loop {
        let now = Instant::now();
        if guard.expire(now) {
            drop(guard);
            CHANGED.notify_all();
            publish();
            guard = store();
            continue;
        }
        guard = match guard.next_deadline() {
            None => REAPER_WAKE.wait(guard).unwrap_or_else(PoisonError::into_inner),
            Some(deadline) => {
                REAPER_WAKE
                    .wait_timeout(guard, deadline.saturating_duration_since(now))
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            }
        };
    }
}

#[cfg(test)]
pub(super) fn waiting(id: &str) -> usize {
    store().waiting(&Origin::LocalApi, id)
}

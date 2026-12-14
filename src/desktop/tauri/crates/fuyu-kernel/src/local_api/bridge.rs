use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Mutex, OnceLock, PoisonError,
    },
    time::Duration,
};
use super::routes::{ApiCall, ApiError};
use crate::commands::{CommandError, CommandTable};

pub const REQUEST_EVENT: &str = "local-api-request";
const TABLE_COMMANDS: &[&str] = &[
    "todos.list",
    "todos.get",
    "todos.days",
    "todos.add",
    "todos.update",
    "todos.remove",
    "note.get",
    "note.set",
];
const KEPT_BY_ISLAND: &str = "unavailable";
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);
const TODOS_READY_TIMEOUT: Duration = Duration::from_secs(10);

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static PENDING: OnceLock<Mutex<HashMap<u64, mpsc::Sender<BridgeResponse>>>> = OnceLock::new();

#[derive(Debug, Clone, Serialize)]
struct BridgeRequest {
    id: u64,
    method: &'static str,
    params: Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BridgeResponse {
    ok: bool,
    #[serde(default)]
    status: Option<u16>,
    #[serde(default)]
    data: Value,
    #[serde(default)]
    error: Option<String>,
}

fn pending() -> &'static Mutex<HashMap<u64, mpsc::Sender<BridgeResponse>>> {
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

fn island_open(open: bool) -> Result<(), ApiError> {
    if open {
        Ok(())
    } else {
        Err(ApiError::new(503, "The island is not open."))
    }
}

pub(super) fn require_island() -> Result<(), ApiError> {
    island_open(super::service().is_ok_and(|service| service.host.island_open()))
}

fn table_error(method: &str, error: CommandError) -> ApiError {
    let message = error.message.strip_prefix(method).and_then(|rest| rest.strip_prefix(": ")).unwrap_or(&error.message);
    ApiError::new(error.status.unwrap_or(500), message)
}

pub(super) fn from_table(table: &CommandTable, call: &ApiCall) -> Option<Result<Value, ApiError>> {
    if !TABLE_COMMANDS.contains(&call.method) {
        return None;
    }
    match table.call(call.method, call.params.clone()) {
        Ok(answer) => Some(Ok(answer)),
        Err(error) if error.code == KEPT_BY_ISLAND => None,
        Err(error) => Some(Err(table_error(call.method, error))),
    }
}

pub fn dispatch(call: ApiCall) -> Result<Value, ApiError> {
    if TABLE_COMMANDS.contains(&call.method) {
        if let Some(kernel) = super::service().ok().and_then(|service| service.host.kernel()) {
            kernel.todos().wait_until_decided(TODOS_READY_TIMEOUT);
            if let Some(answer) = from_table(kernel.commands(), &call) {
                return answer;
            }
        }
    }
    require_island()?;
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (sender, receiver) = mpsc::channel();
    pending()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(id, sender);

    let request = BridgeRequest {
        id,
        method: call.method,
        params: call.params,
    };
    if let Err(error) = send(request) {
        forget(id);
        return Err(ApiError::new(503, format!("The island is not available: {error}")));
    }

    let answer = receiver.recv_timeout(ANSWER_TIMEOUT);
    forget(id);
    match answer {
        Ok(response) if response.ok => Ok(response.data),
        Ok(response) => Err(ApiError::new(
            response.status.filter(|status| (400..600).contains(status)).unwrap_or(400),
            response.error.unwrap_or_else(|| "The request failed.".into()),
        )),
        Err(_) => Err(ApiError::new(504, "The island did not answer in time.")),
    }
}

fn send(request: BridgeRequest) -> Result<(), String> {
    let payload = serde_json::to_value(request).map_err(|error| error.to_string())?;
    super::service()?.host.send_to_island(REQUEST_EVENT, payload)
}

pub fn complete(id: u64, response: BridgeResponse) {
    let sender = pending()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&id);
    if let Some(sender) = sender {
        let _ = sender.send(response);
    }
}

fn forget(id: u64) {
    pending()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&id);
}

#[cfg(test)]
mod tests {
    use super::island_open;

    #[test]
    fn without_an_island_the_answer_is_immediate_and_says_so() {
        assert!(island_open(true).is_ok());
        assert!(matches!(island_open(false), Err(error) if error.status == 503 && error.message == "The island is not open."));
    }
}

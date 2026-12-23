use fuyu_kernel::translation::{
    ask::{ask, host_purpose, status_for_host as host_status, Answer, AskMessage, HostReadiness, Readiness},
    saved_settings,
    stops::{stop, stoppable},
};
use plugin_base::{host_service, Call};
use serde_json::json;
use tauri::ipc::Channel;

use crate::user_error::UserError;

#[tauri::command]
pub async fn ai_status(provider: Option<String>, base_url: Option<String>, model: Option<String>) -> Result<Readiness, UserError> {
    fuyu_kernel::translation::ask::ai_status(super::hooks(), provider, base_url, model).await
}

#[host_service("translator.askStatus")]
async fn status_for_host(provider: Option<String>, model: Option<String>) -> Result<HostReadiness, UserError> {
    host_status(super::hooks(), provider, model).await
}

#[tauri::command]
pub fn stop_ai_request(request_id: String) {
    stop(&request_id);
}

#[tauri::command]
#[expect(clippy::too_many_arguments, reason = "IPC parameters match the frontend invoke contract")]
pub async fn ask_ai(
    messages: Vec<AskMessage>,
    system: Option<String>,
    provider: Option<String>,
    base_url: Option<String>,
    model: Option<String>,
    reasoning_effort: Option<String>,
    on_chunk: Channel<String>,
    request_id: Option<String>,
) -> Result<Answer, UserError> {
    let send = |piece: String| on_chunk.send(piece).is_ok();
    stoppable(request_id, ask(super::hooks(), &messages, system.as_deref(), provider.as_deref(), base_url.as_deref(), model.as_deref(), reasoning_effort.as_deref(), &send)).await
}

#[host_service("translator.ask", timeout_ms = 300_000)]
async fn ask_for_host(messages: Vec<AskMessage>, system: Option<String>, provider: Option<String>, model: Option<String>, call: &Call) -> Result<Answer, UserError> {
    let choice = saved_settings::read().resolve_for_host_purpose(host_purpose(&messages), provider.as_deref(), model.as_deref());
    let send = |piece: String| call.progress(json!({ "piece": piece }));
    ask(super::hooks(), &messages, system.as_deref(), Some(&choice.provider), None, choice.model.as_deref(), choice.reasoning_effort.as_deref(), &send).await
}

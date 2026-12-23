use fuyu_kernel::translation::{request::Translated, rewrite::rewrite, saved_settings, stops::stoppable};
use plugin_base::{host_service, Call};
use serde_json::json;
use tauri::ipc::Channel;

use crate::user_error::UserError;

#[tauri::command]
#[expect(clippy::too_many_arguments, reason = "IPC parameters match the frontend invoke contract")]
pub async fn rewrite_text(
    text: String,
    task: String,
    prompt: Option<String>,
    provider: Option<String>,
    base_url: Option<String>,
    model: Option<String>,
    reasoning_effort: Option<String>,
    on_chunk: Channel<String>,
    request_id: Option<String>,
) -> Result<String, UserError> {
    let send = |piece: String| {
        let _ = on_chunk.send(piece);
        true
    };
    stoppable(request_id, rewrite(super::hooks(), text, task, prompt, provider, base_url, model, reasoning_effort, &send)).await.map(|translated| translated.text)
}

#[host_service("translator.rewrite", timeout_ms = 120_000)]
async fn rewrite_for_host(text: String, task: String, prompt: Option<String>, provider: Option<String>, model: Option<String>, call: &Call) -> Result<Translated, UserError> {
    let choice = saved_settings::read().resolve_for_host_purpose(saved_settings::AiPurpose::Ask, provider.as_deref(), model.as_deref());
    let send = |piece: String| call.progress(json!({ "piece": piece }));
    rewrite(super::hooks(), text, task, prompt, Some(choice.provider), None, choice.model, choice.reasoning_effort, &send).await
}

use plugin_base::{host_service, ServeError};

#[allow(unused_imports)]
pub(crate) use fuyu_kernel::agent_status::transcript::{
    ResultDetail, ToolEdit, ToolOutput, TranscriptBlock, TranscriptMessage, TranscriptTail, TranscriptWatch,
    TranscriptWatchEntry,
};
use fuyu_kernel::agent_status::transcript::{
    on_connection_gone, set_subscriptions, tail_in, tool_output_in,
};

use super::host::{dirs, switched_on, to_serve_error};
use crate::system::windows_home_dir;

#[host_service("agents.transcript.tail")]
fn tail_for_host(
    provider: String,
    session_id: String,
    limit: Option<u32>,
    cursor: Option<String>,
) -> Result<TranscriptTail, ServeError> {
    switched_on()?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    tail_in(
        &home_dir,
        &app_dir,
        &agent_dir,
        &provider,
        &session_id,
        limit.map(|value| value as usize),
        cursor.as_deref(),
    )
    .map_err(to_serve_error)
}

#[host_service("agents.transcript.toolOutput")]
fn tool_output_for_host(
    provider: String,
    session_id: String,
    call_id: String,
    max_bytes: Option<u32>,
) -> Result<ToolOutput, ServeError> {
    switched_on()?;
    let (_, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    tool_output_in(&home_dir, &agent_dir, &provider, &session_id, &call_id, max_bytes.map(|value| value as usize))
        .map_err(to_serve_error)
}

#[host_service("agents.transcript.watch")]
fn watch_for_host(
    call: &plugin_base::Call,
    subscriptions: Vec<TranscriptWatchEntry>,
) -> Result<TranscriptWatch, ServeError> {
    let connection_id = call.connection_id();
    if !subscriptions.is_empty() && !call.peer_gone() {
        switched_on()?;
    }
    let active = if call.peer_gone() { Vec::new() } else { subscriptions };
    let (count, needs_hook) = set_subscriptions(connection_id, active).map_err(to_serve_error)?;
    if needs_hook {
        call.on_peer_gone(move || on_connection_gone(connection_id));
    }
    Ok(TranscriptWatch {
        watching: count > 0,
        subscriptions: count,
    })
}

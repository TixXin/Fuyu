pub use fuyu_kernel::agent_status::git_state::AgentGitState;

#[tauri::command]
pub async fn get_agent_session_git_state(cwd: String, since: Option<u64>) -> Result<Option<AgentGitState>, String> {
    tauri::async_runtime::spawn_blocking(move || fuyu_kernel::agent_status::git_state::cached_state(&cwd, since))
        .await
        .map_err(|error| format!("Failed to join the session git task: {error}"))
}

#[tauri::command]
pub async fn open_agent_session_pr(cwd: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || fuyu_kernel::agent_status::git_state::open_pr(&cwd))
        .await
        .map_err(|error| format!("Failed to join the open PR task: {error}"))?
}

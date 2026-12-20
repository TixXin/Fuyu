use crate::agent_status::{antigravity, antigravity_focus, window_focus};

const VSCODE_FAMILY_EDITORS: &[&str] = &[
    "visual studio code",
    "visual studio code - insiders",
    "vs code",
    "vs code insiders",
    "code",
    "code - insiders",
    "cursor",
    "windsurf",
    "vscodium",
    "trae",
    "trae cn",
    "kiro",
];

pub(super) fn is_codex_gui_originator(originator: &str) -> bool {
    matches!(
        originator.trim().to_ascii_lowercase().as_str(),
        "codex desktop" | "codex_work_desktop" | "codex_vscode"
    )
}

pub(super) fn is_codex_gui_host(provider: &str, host_app: Option<&str>, host_exe: Option<&str>) -> bool {
    if provider != "codex" {
        return false;
    }
    host_app.is_some_and(|app| {
        let lower = app.trim().to_ascii_lowercase();
        matches!(lower.as_str(), "codex" | "codex_work_desktop")
            || (lower == "vs code" && host_exe.is_none())
    })
}

fn is_gui_provider(
    provider: &str,
    session_id: &str,
    antigravity_product: Option<antigravity_focus::Product>,
) -> bool {
    if provider == "claudeCode" && session_id.starts_with("local_") {
        return true;
    }
    if provider == antigravity::PROVIDER && antigravity_product != Some(antigravity_focus::Product::Cli) {
        return true;
    }
    matches!(provider, "workbuddy" | "cursor" | "doubao" | "trae" | "traeCn" | "zcode")
}

pub(super) fn is_vscode_family_editor(host_app: Option<&str>, host_exe: Option<&str>) -> bool {
    let matches_name = |raw: &str| {
        let lower = raw.trim().to_ascii_lowercase();
        let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
        VSCODE_FAMILY_EDITORS.contains(&stem)
    };
    host_app.is_some_and(matches_name)
        || host_exe.is_some_and(|exe| {
            let name = window_focus::app_name(exe);
            matches_name(&name)
        })
}

#[cfg(test)]
pub(super) fn is_gui_session(provider: &str, session_id: &str, host_app: Option<&str>) -> bool {
    is_gui_session_with_product(provider, session_id, host_app, None, None, false)
}

pub(super) fn is_gui_session_with_product(
    provider: &str,
    session_id: &str,
    host_app: Option<&str>,
    host_exe: Option<&str>,
    antigravity_product: Option<antigravity_focus::Product>,
    codex_gui: bool,
) -> bool {
    if codex_gui || is_codex_gui_host(provider, host_app, host_exe) || is_gui_provider(provider, session_id, antigravity_product) {
        return true;
    }
    if let Some(app) = host_app {
        let lower = app.trim().to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "claude" | "codex" | "codex_work_desktop" | "antigravity" | "antigravity ide" | "workbuddy" | "cursor" | "dsh" | "deepseek harness"
        ) {
            return true;
        }
    }
    false
}

#[expect(clippy::too_many_arguments, reason = "pure classification inputs mirroring SessionContext fields")]
pub(super) fn l3_reason_code_with_codex(
    provider: &str,
    session_id: &str,
    host_app: Option<&str>,
    host_exe: Option<&str>,
    has_chain: bool,
    remote: bool,
    antigravity_product: Option<antigravity_focus::Product>,
    codex_gui: bool,
) -> &'static str {
    if remote {
        return "UNSUPPORTED";
    }
    if codex_gui || is_codex_gui_host(provider, host_app, host_exe) {
        return "UNSUPPORTED";
    }
    if has_chain
        && !is_gui_provider(provider, session_id, antigravity_product)
        && is_vscode_family_editor(host_app, host_exe)
    {
        return "NEEDS_IDE_EXTENSION";
    }
    if is_gui_session_with_product(provider, session_id, host_app, host_exe, antigravity_product, codex_gui) {
        return "UNSUPPORTED";
    }
    let cli_resumable = matches!(provider, "claudeCode" | "codex")
        || (provider == antigravity::PROVIDER
            && antigravity_product == Some(antigravity_focus::Product::Cli));
    if !cli_resumable {
        return "UNSUPPORTED";
    }
    "NO_CONTROL_CHANNEL"
}

#[cfg(test)]
pub(super) fn l3_reason_code(
    provider: &str,
    session_id: &str,
    host_app: Option<&str>,
    host_exe: Option<&str>,
    has_chain: bool,
    remote: bool,
    antigravity_product: Option<antigravity_focus::Product>,
) -> &'static str {
    l3_reason_code_with_codex(provider, session_id, host_app, host_exe, has_chain, remote, antigravity_product, false)
}

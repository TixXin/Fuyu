use std::{collections::HashMap, path::Path};

use serde::Serialize;

use super::orca;
use super::session_memory::{self, SeenSession};
use super::session_process::{ancestor_chain, running_sessions};
use super::session_records;
use super::snapshot::current_unix_millis;
use super::sessions::AgentSessionSummary;
use super::window_focus::{app_name, NOT_SESSION_HOSTS};
use fuyu_platform::platform;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionHost {
    pub name: String,
    pub exe: Option<String>,
    pub kind: &'static str,
}

const KNOWN_HOSTS: &[(&str, &str, &str)] = &[
    ("orca", "Orca", "terminal"),
    ("windowsterminal", "Windows Terminal", "terminal"),
    ("wezterm-gui", "WezTerm", "terminal"),
    ("alacritty", "Alacritty", "terminal"),
    ("warp", "Warp", "terminal"),
    ("tabby", "Tabby", "terminal"),
    ("hyper", "Hyper", "terminal"),
    ("conemu64", "ConEmu", "terminal"),
    ("mintty", "Git Bash", "terminal"),
    ("powershell", "Windows PowerShell", "terminal"),
    ("pwsh", "PowerShell", "terminal"),
    ("cmd", "cmd", "terminal"),
    ("code", "VS Code", "editor"),
    ("code - insiders", "VS Code Insiders", "editor"),
    ("vscodium", "VSCodium", "editor"),
    ("cursor", "Cursor", "editor"),
    ("windsurf", "Windsurf", "editor"),
    ("trae", "Trae", "editor"),
    ("kiro", "Kiro", "editor"),
    ("zed", "Zed", "editor"),
    ("idea64", "IntelliJ IDEA", "editor"),
    ("pycharm64", "PyCharm", "editor"),
    ("webstorm64", "WebStorm", "editor"),
    ("rustrover64", "RustRover", "editor"),
    ("codex", "Codex", "app"),
    ("claude", "Claude", "app"),
    ("antigravity", "Antigravity", "app"),
    ("antigravity ide", "Antigravity IDE", "app"),
    ("antigravity-ide", "Antigravity IDE", "app"),
    ("workbuddy", "WorkBuddy", "app"),
    ("workbuddy-app", "WorkBuddy", "app"),
    ("workbuddyai", "WorkBuddy", "app"),
    ("workbuddyai-app", "WorkBuddy", "app"),
    ("zcode", "ZCode", "app"),
    ("opencode", "OpenCode", "app"),
    ("pideck", "PiDeck", "app"),
    ("picove", "PiCove", "app"),
    ("doubao", "Doubao", "app"),
    ("trae cn", "TRAE CN", "editor"),
    ("terminal", "Terminal", "terminal"),
    ("iterm", "iTerm2", "terminal"),
    ("iterm2", "iTerm2", "terminal"),
    ("ghostty", "Ghostty", "terminal"),
    ("wezterm", "WezTerm", "terminal"),
    ("visual studio code", "VS Code", "editor"),
    ("visual studio code - insiders", "VS Code Insiders", "editor"),
    ("intellij idea", "IntelliJ IDEA", "editor"),
    ("pycharm", "PyCharm", "editor"),
    ("webstorm", "WebStorm", "editor"),
    ("rustrover", "RustRover", "editor"),
];

pub fn known_host_name(app: &str) -> Option<&'static str> {
    KNOWN_HOSTS
        .iter()
        .find(|(known, _, _)| *known == app)
        .map(|&(_, name, _)| name)
}

pub fn app_display_name(app: &str, exe: Option<&str>) -> String {
    if let Some(name) = known_host_name(app) {
        return name.to_string();
    }
    if let Some(exe) = exe {
        return host_for_exe(exe).name;
    }
    app.to_string()
}

pub fn host_for_exe(exe: &str) -> SessionHost {
    let app = app_name(exe);
    let (name, kind) = KNOWN_HOSTS
        .iter()
        .find(|(known, _, _)| *known == app)
        .map(|&(_, name, kind)| (name.to_string(), kind))
        .unwrap_or_else(|| {
            #[cfg(target_os = "macos")]
            if let Some(bundle) = fuyu_platform::macos::apps::outer_app_name(exe) {
                return (bundle, "app");
            }
            let stem = Path::new(exe)
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or(app);
            (stem, "app")
        });
    SessionHost { name, exe: Some(exe.to_string()), kind }
}

pub fn codex_host(originator: &str) -> SessionHost {
    let (name, kind) = match originator {
        "Codex Desktop" => ("Codex", "app"),
        "codex_cli_rs" | "codex_exec" => ("Codex CLI", "terminal"),
        "codex_vscode" => ("VS Code", "editor"),
        other => (other, "app"),
    };
    SessionHost { name: name.to_string(), exe: None, kind }
}

pub fn host_of_chain(chain: &[u32], windows: &HashMap<u32, String>) -> Option<String> {
    chain.iter().find_map(|pid| {
        windows
            .get(pid)
            .filter(|exe| !NOT_SESSION_HOSTS.contains(&app_name(exe).as_str()))
            .cloned()
    })
}

pub fn host_from_env(
    var: impl Fn(&str) -> Option<String>,
    open: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let var = |name: &str| var(name).filter(|value| !value.is_empty());
    if var("ORCA_AGENT_SESSION_ID").is_some() || var("ORCA_TERMINAL_HANDLE").is_some() {
        if let Some(exe) = open(orca::ORCA_APP) {
            return Some(exe);
        }
    }
    match var("TERM_PROGRAM").map(|program| program.to_lowercase()).as_deref() {
        Some("wezterm") => var("WEZTERM_EXECUTABLE").or_else(|| open("wezterm-gui")).or_else(|| open("wezterm")),
        Some("vscode") => var("VSCODE_GIT_ASKPASS_NODE").or_else(|| open("code")).or_else(|| open("visual studio code")),
        Some("ghostty") => open("ghostty"),
        Some("apple_terminal") => open("terminal"),
        Some("iterm.app") => open("iterm").or_else(|| open("iterm2")),
        Some("mintty") => open("mintty"),
        _ if var("WT_SESSION").is_some() => open("windowsterminal"),
        _ => None,
    }
}

const HOST_RETRY_MS: i64 = 30_000;

pub fn orca_host(orca_exe: Option<&str>) -> SessionHost {
    match orca_exe {
        Some(exe) => host_for_exe(exe),
        None => SessionHost { name: "Orca".to_string(), exe: None, kind: "terminal" },
    }
}

pub fn attach_hosts(home_dir: &Path, app_dir: Option<&Path>, sessions: &mut [AgentSessionSummary]) {
    let now = current_unix_millis();
    orca::remember_session_replies(
        sessions
            .iter()
            .map(|session| (session.session_id.as_str(), session.last_message.as_deref())),
    );
    let running = running_sessions(home_dir);
    let record = |id: &str| app_dir.and_then(|dir| session_records::read(dir, id));
    let unknown: Vec<(String, u32, Option<String>, Option<String>)> = sessions
        .iter()
        .filter_map(|session| {
            let recorded = record(&session.session_id);
            let pid = recorded.as_ref().and_then(|recorded| recorded.live_pid()).or_else(|| {
                (session.provider == "claudeCode").then(|| running.get(&session.session_id).copied()).flatten()
            })?;
            let tab = recorded.as_ref().and_then(session_records::SessionRecord::orca_handle);
            let chat = recorded.as_ref().and_then(session_records::SessionRecord::orca_chat);
            Some((session.session_id.clone(), pid, tab, chat))
        })
        .filter(|(id, pid, _, _)| {
            session_memory::get(app_dir, id).is_none_or(|seen| {
                seen.pid != *pid || (seen.host_exe.is_none() && now - seen.seen_at > HOST_RETRY_MS)
            })
        })
        .collect();
    let mut windows_cache: Option<HashMap<u32, String>> = None;
    if !unknown.is_empty() {
        let windows = windows_cache.get_or_insert_with(window_owners);
        let parents = platform::process_tree::parent_process_ids();
        for (id, pid, recorded_tab, recorded_chat) in unknown {
            let chain = ancestor_chain(pid, &parents, platform::process_times::start_time);
            let orca_handle = orca::terminal_handle_of_process(pid).or(recorded_tab);
            let orca_chat = orca::chat_of_process(pid).or(recorded_chat);
            let find_open = |app: &str| windows.values().find(|exe| app_name(exe) == app).cloned();
            let seen = SeenSession {
                pid,
                started: platform::process_times::start_time(pid),
                host_exe: host_of_chain(&chain, windows)
                    .or_else(|| {
                        let var = |name: &str| platform::process_env::environment_variable(pid, name);
                        host_from_env(var, find_open)
                    })
                    .or_else(|| (orca_handle.is_some() || orca_chat.is_some()).then(|| find_open(orca::ORCA_APP)).flatten()),
                orca_handle,
                orca_chat,
                seen_at: now,
            };
            session_memory::remember(app_dir, &id, seen);
        }
    }

    for session in sessions.iter_mut() {
        let seen = session_memory::get(app_dir, &session.session_id).and_then(|seen| seen.host_exe);
        if let Some(exe) = seen {
            session.host = Some(host_for_exe(&exe));
        }
    }

    if let Some(dir) = app_dir {
        if sessions.iter().any(|session| session.host.is_none()) {
            let chat_records = orca::chat_records_map(dir);
            if !chat_records.is_empty() {
                let windows = windows_cache.get_or_insert_with(window_owners);
                let orca_exe = windows
                    .values()
                    .find(|exe| app_name(exe) == orca::ORCA_APP)
                    .cloned();
                let host = orca_host(orca_exe.as_deref());
                for session in sessions.iter_mut() {
                    if session.host.is_none() && chat_records.contains_key(&session.session_id) {
                        session.host = Some(host.clone());
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
fn window_owners() -> HashMap<u32, String> {
    use fuyu_platform::win32;
    use std::collections::HashSet;
    let mut owners = HashSet::new();
    let _ = win32::window::for_each_top_level_window(|window| {
        if win32::window::is_visible(window)
            && !win32::window::has_owner(window)
            && !win32::window::window_text(window, 2).is_empty()
        {
            owners.insert(win32::process::window_process_id(window));
        }
    });
    owners
        .into_iter()
        .filter_map(|pid| win32::process::image_path(pid).map(|exe| (pid, exe)))
        .collect()
}

#[cfg(target_os = "macos")]
fn window_owners() -> HashMap<u32, String> {
    fuyu_platform::macos::apps::regular_apps().into_iter().collect()
}

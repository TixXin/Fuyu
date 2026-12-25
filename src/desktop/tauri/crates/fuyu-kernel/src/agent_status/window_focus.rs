#![cfg_attr(not(windows), allow(dead_code))]

use std::path::Path;

#[cfg(windows)]
use windows::Win32::Foundation::HWND;

#[cfg(windows)]
use fuyu_platform::win32;

const EDITORS: &[&str] = &[
    "visual studio code",
    "visual studio code - insiders",
    "code",
    "code - insiders",
    "cursor",
    "windsurf",
    "trae",
    "trae cn",
    "kiro",
    "vscodium",
    "zed",
    "intellij idea",
    "pycharm",
    "webstorm",
    "rustrover",
    "idea64",
    "pycharm64",
    "webstorm64",
    "rustrover64",
    "antigravity",
    "antigravity ide",
    "antigravity-ide",
    "workbuddy",
    "workbuddy-app",
    "workbuddy ai",
    "workbuddyai",
    "workbuddyai-app",
    "zcode",
];
const TERMINALS: &[&str] = &[
    "terminal",
    "iterm",
    "iterm2",
    "ghostty",
    "wezterm",
    "windowsterminal",
    "wezterm-gui",
    "alacritty",
    "warp",
    "tabby",
    "conemu64",
    "mintty",
    "powershell",
    "pwsh",
    "cmd",
];
const CODEX_APPS: &[&str] = &["codex"];
pub const WINDOWS_TERMINAL: &str = "windowsterminal";

const WINDOW_TITLE_UNITS: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowCandidate {
    pub title: String,
    pub app: String,
}

#[derive(Debug, Default)]
pub struct SessionHints<'a> {
    pub folder: Option<&'a str>,
    pub ancestors: &'a [String],
    pub title: Option<&'a str>,
    pub is_codex: bool,
}

pub fn best_window(candidates: &[WindowCandidate], hints: &SessionHints) -> Option<usize> {
    let folder = hints
        .folder
        .map(str::to_lowercase)
        .filter(|folder| !folder.is_empty());
    let title = hints
        .title
        .map(|title| title.trim_end_matches('…').trim().to_lowercase())
        .filter(|title| title.chars().count() >= 2);

    let score = |candidate: &WindowCandidate| {
        let window_title = candidate.title.to_lowercase();
        let is_editor = EDITORS.contains(&candidate.app.as_str());
        let is_terminal = TERMINALS.contains(&candidate.app.as_str());
        let has_title = title
            .as_ref()
            .is_some_and(|title| window_title.contains(title));
        let has_folder = |matches: fn(&str, &str) -> bool| {
            folder
                .as_ref()
                .is_some_and(|folder| matches(&window_title, folder))
        };
        let has_ancestor = || {
            hints
                .ancestors
                .iter()
                .any(|ancestor| segment_names_folder(&window_title, &ancestor.to_lowercase()))
        };
        match () {
            _ if (is_editor || is_terminal) && has_title => 4,
            _ if is_editor && has_folder(segment_names_folder) => 3,
            _ if is_terminal && has_folder(path_names_folder) => 2,
            _ if is_editor && has_ancestor() => 2,
            _ if hints.is_codex && CODEX_APPS.contains(&candidate.app.as_str()) => 1,
            _ => 0,
        }
    };

    let mut best: Option<(usize, u8)> = None;
    for (index, candidate) in candidates.iter().enumerate() {
        let candidate_score = score(candidate);
        if candidate_score > best.map_or(0, |(_, score)| score) {
            best = Some((index, candidate_score));
        }
    }
    best.map(|(index, _)| index)
}

pub fn preferred_window(candidates: &[WindowCandidate], hints: &SessionHints, prefer_apps: &[String]) -> Option<usize> {
    prefer_apps.iter().find_map(|app| {
        let preferred: Vec<usize> = (0..candidates.len()).filter(|&i| candidates[i].app == *app).collect();
        let subset: Vec<WindowCandidate> = preferred.iter().map(|&i| candidates[i].clone()).collect();
        best_window(&subset, hints).map(|i| preferred[i]).or_else(|| preferred.first().copied())
    })
}

pub fn is_ambiguous_terminal(candidates: &[WindowCandidate], owners: &[u32], index: usize, hints: &SessionHints) -> bool {
    let Some(chosen) = candidates.get(index).filter(|chosen| chosen.app == WINDOWS_TERMINAL) else {
        return false;
    };
    let siblings = (0..candidates.len())
        .filter(|&other| candidates[other].app == chosen.app && owners.get(other) == owners.get(index))
        .count();
    siblings > 1 && best_window(std::slice::from_ref(chosen), hints).is_none()
}

pub fn bare_segment(segment: &str) -> &str {
    let mut text = segment.trim().trim_start_matches(['●', '•', '*']).trim();
    let remote = text.rsplit_once(" [").filter(|(_, label)| label.ends_with(']') && label.contains(": "));
    if let Some((name, _)) = remote {
        text = name.trim();
    }
    for marker in [" (workspace)", " (工作区)", " [administrator]", " [管理员]"] {
        text = text.strip_suffix(marker).unwrap_or(text).trim();
    }
    text
}

fn segment_names_folder(window_title: &str, folder: &str) -> bool {
    window_title
        .split(" - ")
        .flat_map(|segment| segment.split(" — "))
        .any(|segment| bare_segment(segment) == folder)
}

fn path_names_folder(window_title: &str, folder: &str) -> bool {
    window_title
        .split([' ', '\\', '/'])
        .any(|part| part.trim_matches([':', '>', '-', '—']) == folder)
        || segment_names_folder(window_title, folder)
}

#[cfg(target_os = "macos")]
pub fn app_name(image_path: &str) -> String {
    match fuyu_platform::macos::apps::outer_app_name(image_path) {
        Some(bundle) => bundle.to_lowercase(),
        None => Path::new(image_path).file_stem().map(|stem| stem.to_string_lossy().to_lowercase()).unwrap_or_default(),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn app_name(image_path: &str) -> String {
    let name = Path::new(image_path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if name == "chatgpt" && in_codex_package(image_path) {
        return "codex".to_string();
    }
    name
}

#[cfg(any(not(target_os = "macos"), test))]
fn in_codex_package(image_path: &str) -> bool {
    image_path.split(['\\', '/']).any(|part| part.to_lowercase().starts_with("openai.codex_"))
}

pub const NOT_SESSION_HOSTS: &[&str] = &["explorer", "sihost", "svchost", "services", "winlogon", "launchd", "finder", "dock", "loginwindow"];

pub fn window_of_process_chain(
    candidates: &[WindowCandidate],
    owners: &[u32],
    chain: &[u32],
    hints: &SessionHints,
) -> Option<usize> {
    chain.iter().find_map(|pid| {
        let owned: Vec<usize> = (0..candidates.len())
            .filter(|&index| owners.get(index) == Some(pid))
            .filter(|&index| !NOT_SESSION_HOSTS.contains(&candidates[index].app.as_str()))
            .collect();
        let first = *owned.first()?;
        let subset: Vec<WindowCandidate> = owned.iter().map(|&index| candidates[index].clone()).collect();
        Some(best_window(&subset, hints).map_or(first, |index| owned[index]))
    })
}

pub fn fallback_target_window(
    candidates: &[WindowCandidate],
    owners: &[u32],
    visible: &[bool],
    chain: &[u32],
    prefer_apps: &[String],
    hints: &SessionHints,
) -> Option<usize> {
    let pick = |indices: &[usize]| -> Option<usize> {
        if indices.is_empty() {
            return None;
        }
        let subset: Vec<WindowCandidate> = indices.iter().map(|&i| candidates[i].clone()).collect();
        if let Some(best) = best_window(&subset, hints) {
            return Some(indices[best]);
        }
        indices
            .iter()
            .copied()
            .max_by_key(|&i| {
                (
                    u8::from(visible.get(i).copied().unwrap_or(false)),
                    u8::from(!candidates[i].title.is_empty()),
                )
            })
    };
    for pid in chain {
        let owned: Vec<usize> = (0..candidates.len())
            .filter(|&i| owners.get(i) == Some(pid))
            .filter(|&i| !NOT_SESSION_HOSTS.contains(&candidates[i].app.as_str()))
            .collect();
        if let Some(chosen) = pick(&owned) {
            return Some(chosen);
        }
    }
    prefer_apps.iter().find_map(|app| {
        let matched: Vec<usize> = (0..candidates.len())
            .filter(|&i| candidates[i].app == *app)
            .filter(|&i| !NOT_SESSION_HOSTS.contains(&candidates[i].app.as_str()))
            .collect();
        pick(&matched)
    })
}

pub fn candidate_summary(candidates: &[WindowCandidate]) -> String {
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for candidate in candidates {
        if !candidate.app.is_empty() {
            *counts.entry(candidate.app.as_str()).or_insert(0) += 1;
        }
    }
    counts
        .into_iter()
        .take(8)
        .map(|(app, count)| format!("{app}:{count}"))
        .collect::<Vec<_>>()
        .join("|")
}

#[cfg(target_os = "macos")]
pub fn visible_candidate_summary() -> String {
    let own_pid = std::process::id();
    let candidates: Vec<WindowCandidate> = fuyu_platform::macos::apps::regular_apps()
        .into_iter()
        .filter(|(pid, path)| *pid != own_pid && !NOT_SESSION_HOSTS.contains(&app_name(path).as_str()))
        .map(|(_, path)| WindowCandidate { title: String::new(), app: app_name(&path) })
        .collect();
    candidate_summary(&candidates)
}

#[cfg(windows)]
pub fn visible_candidate_summary() -> String {
    let mut candidates = Vec::new();
    let _ = win32::window::for_each_top_level_window(|window| {
        if !win32::window::is_visible(window) || win32::window::has_owner(window) {
            return;
        }
        let process_id = win32::process::window_process_id(window);
        if let Some(path) = win32::process::image_path(process_id) {
            let app = app_name(&path);
            if !NOT_SESSION_HOSTS.contains(&app.as_str()) {
                candidates.push(WindowCandidate { title: String::new(), app });
            }
        }
    });
    candidate_summary(&candidates)
}

#[cfg(target_os = "macos")]
pub fn open_app_exe(app: &str) -> Option<String> {
    fuyu_platform::macos::apps::regular_apps().into_iter().map(|(_, path)| path).find(|path| app_name(path) == app)
}

pub fn should_query_ax_windows(
    app: &str,
    pid: u32,
    chain_hits: bool,
    prefer_hits: bool,
    chain: &[u32],
    prefer_apps: &[String],
) -> bool {
    if NOT_SESSION_HOSTS.contains(&app) {
        return false;
    }
    if chain_hits {
        return chain.contains(&pid);
    }
    if prefer_hits {
        return prefer_apps.iter().any(|wanted| wanted == app);
    }
    EDITORS.contains(&app) || TERMINALS.contains(&app) || CODEX_APPS.contains(&app)
}

#[cfg(target_os = "macos")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusedWindow {
    pub process_id: u32,
    pub app: String,
    pub in_front: bool,
    pub window_raised: bool,
}

#[cfg(target_os = "macos")]
pub fn focus_session_window(
    hints: &SessionHints,
    chain: &[u32],
    prefer_apps: &[String],
) -> Option<FocusedWindow> {
    use fuyu_platform::macos::{accessibility, apps};
    let own_pid = std::process::id();
    let apps_running: Vec<(u32, String)> = apps::regular_apps()
        .into_iter()
        .filter(|(pid, path)| *pid != own_pid && !NOT_SESSION_HOSTS.contains(&app_name(path).as_str()))
        .collect();
    let chain_hits = chain
        .iter()
        .any(|pid| apps_running.iter().any(|(owner, _)| owner == pid));
    let prefer_hits = !chain_hits
        && prefer_apps
            .iter()
            .any(|wanted| apps_running.iter().any(|(_, path)| app_name(path) == *wanted));

    let mut entries: Vec<(u32, Option<accessibility::Element>)> = Vec::new();
    let mut candidates: Vec<WindowCandidate> = Vec::new();
    for (pid, path) in &apps_running {
        let app = app_name(path);
        let ax_windows = if should_query_ax_windows(&app, *pid, chain_hits, prefer_hits, chain, prefer_apps) {
            i32::try_from(*pid).ok().map(accessibility::app_windows).unwrap_or_default()
        } else {
            Vec::new()
        };
        if ax_windows.is_empty() {
            entries.push((*pid, None));
            candidates.push(WindowCandidate { title: String::new(), app });
        } else {
            for (window, title) in ax_windows {
                entries.push((*pid, Some(window)));
                candidates.push(WindowCandidate { title, app: app.clone() });
            }
        }
    }

    let owners: Vec<u32> = entries.iter().map(|&(pid, _)| pid).collect();
    let index = window_of_process_chain(&candidates, &owners, chain, hints)
        .or_else(|| preferred_window(&candidates, hints, prefer_apps))
        .or_else(|| best_window(&candidates, hints))?;
    let (process_id, ref ax_window) = entries[index];
    let window_raised = ax_window.as_ref().is_some_and(accessibility::Element::raise_window);
    let in_front = i32::try_from(process_id).is_ok_and(|pid| {
        if window_raised {
            let activated = apps::activate_main_window(pid);
            if let Some(window) = ax_window {
                let _ = window.perform("AXRaise");
            }
            activated
        } else {
            apps::activate(pid)
        }
    });
    Some(FocusedWindow {
        process_id,
        app: candidates[index].app.clone(),
        in_front,
        window_raised,
    })
}

#[cfg(target_os = "macos")]
pub fn session_tty(chain: &[u32], override_tty: Option<&str>) -> Option<String> {
    override_tty
        .map(str::to_string)
        .or_else(|| chain.iter().find_map(|pid| fuyu_platform::macos::proc_info::tty_path(*pid)))
}

#[cfg(target_os = "macos")]
pub fn select_mac_terminal_tab(
    focused: &FocusedWindow,
    chain: &[u32],
    override_tty: Option<&str>,
) -> Option<bool> {
    if !fuyu_platform::macos::terminal_tabs::supports(&focused.app) {
        return None;
    }
    let Some(tty) = session_tty(chain, override_tty) else {
        return Some(false);
    };
    Some(fuyu_platform::macos::terminal_tabs::select(&focused.app, &tty))
}

#[cfg(windows)]
pub fn open_app_exe(app: &str) -> Option<String> {
    let mut found = None;
    let _ = win32::window::for_each_top_level_window(|window| {
        if found.is_some() || !win32::window::is_visible(window) || win32::window::has_owner(window) {
            return;
        }
        let process_id = win32::process::window_process_id(window);
        if let Some(path) = win32::process::image_path(process_id).filter(|path| app_name(path) == app) {
            found = Some(path);
        }
    });
    found
}

#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusedWindow {
    pub window: HWND,
    pub process_id: u32,
    pub app: String,
    pub in_front: bool,
    pub console_host: bool,
}

#[cfg(windows)]
pub fn focus_window(window: HWND, process_id: u32, app: String, console_host: bool) -> FocusedWindow {
    if !win32::window::is_visible(window) {
        win32::window::show_window(window);
    }
    win32::window::allow_set_foreground_window(process_id);
    let in_front = win32::window::force_foreground(window);
    if !in_front {
        win32::window::flash(window);
    }
    FocusedWindow { window, process_id, app, in_front, console_host }
}

#[cfg(windows)]
pub fn focus_session_window(
    hints: &SessionHints,
    chain: &[u32],
    prefer_apps: &[String],
) -> Option<FocusedWindow> {
    let mut windows = Vec::new();
    let mut candidates = Vec::new();
    let mut fallback_windows = Vec::new();
    let mut fallback_candidates = Vec::new();
    let mut fallback_visible = Vec::new();
    let enumerated = win32::window::for_each_top_level_window(|window| {
        if win32::window::has_owner(window) {
            return;
        }
        let visible = win32::window::is_visible(window);
        let title = win32::window::window_text(window, WINDOW_TITLE_UNITS);
        let process_id = win32::process::window_process_id(window);
        let Some(path) = win32::process::image_path(process_id) else {
            return;
        };
        let app = app_name(&path);
        if visible && !title.is_empty() {
            windows.push((window, process_id));
            candidates.push(WindowCandidate { title, app });
            return;
        }
        let targeted = chain.contains(&process_id) || prefer_apps.iter().any(|wanted| wanted == &app);
        if targeted
            && !NOT_SESSION_HOSTS.contains(&app.as_str())
            && !win32::window::is_tool_or_no_activate(window)
        {
            fallback_windows.push((window, process_id));
            fallback_candidates.push(WindowCandidate { title, app });
            fallback_visible.push(visible);
        }
    });
    if enumerated.is_err() {
        return None;
    }

    let owners: Vec<u32> = windows.iter().map(|&(_, process_id)| process_id).collect();
    let index = window_of_process_chain(&candidates, &owners, chain, hints)
        .or_else(|| preferred_window(&candidates, hints, prefer_apps))
        .or_else(|| best_window(&candidates, hints));
    if index.is_some_and(|index| is_ambiguous_terminal(&candidates, &owners, index, hints)) {
        return None;
    }
    let chosen = index
        .and_then(|index| windows.get(index).map(|&(window, pid)| (window, pid, candidates[index].app.clone())))
        .or_else(|| {
            let fallback_owners: Vec<u32> = fallback_windows.iter().map(|&(_, pid)| pid).collect();
            let index = fallback_target_window(
                &fallback_candidates,
                &fallback_owners,
                &fallback_visible,
                chain,
                prefer_apps,
                hints,
            )?;
            let &(window, pid) = fallback_windows.get(index)?;
            Some((window, pid, fallback_candidates[index].app.clone()))
        })?;
    let (window, process_id, app) = chosen;
    Some(focus_window(window, process_id, app, false))
}

#[cfg(test)]
mod codex_package_tests {
    use super::in_codex_package;

    const DESKTOP: &str = r"C:\Program Files\WindowsApps\OpenAI.Codex_26.1218.6710.0_x64__2p2nqsd0c76g0\app\ChatGPT.exe";

    #[test]
    fn only_the_codex_package_counts_as_codex() {
        assert!(in_codex_package(DESKTOP));
        assert!(in_codex_package(&DESKTOP.to_uppercase()));
        assert!(!in_codex_package(r"C:\Program Files\WindowsApps\OpenAI.ChatGPT-Desktop_1.2025.0_x64__2p2nqsd0c76g0\app\ChatGPT.exe"));
        assert!(!in_codex_package(r"C:\Program Files\WindowsApps\OpenAI.CodexPrimaryRuntime.v26_26.1.0_x64__3k8sg7r9htsxt\node.exe"));
        assert!(!in_codex_package(r"C:\Users\a\projects\openai.codex\ChatGPT.exe"));
    }

    #[cfg(windows)]
    #[test]
    fn a_codex_session_finds_the_desktop_window_that_runs_as_chatgpt() {
        use super::{app_name, best_window, SessionHints, WindowCandidate};
        let window = |path: &str| WindowCandidate { title: "ChatGPT".to_string(), app: app_name(path) };
        let codex = SessionHints { is_codex: true, ..SessionHints::default() };
        let chat = r"C:\Program Files\WindowsApps\OpenAI.ChatGPT-Desktop_1.2025.0_x64__2p2nqsd0c76g0\app\ChatGPT.exe";
        assert_eq!(app_name(DESKTOP), "codex");
        assert_eq!(app_name(chat), "chatgpt");
        assert_eq!(best_window(&[window(chat), window(DESKTOP)], &codex), Some(1));
        assert_eq!(best_window(&[window(chat)], &codex), None);
        assert_eq!(best_window(&[window(DESKTOP)], &SessionHints::default()), None);
    }
}

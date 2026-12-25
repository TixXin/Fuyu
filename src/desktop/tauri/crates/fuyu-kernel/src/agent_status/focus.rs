use std::path::Path;

use super::editor_terminal::{self, EditorTerminal};
use super::focus_log::Attempt;
use super::orca;
use super::orca_bots;
use super::orca_focus;
use super::orca_sessions::{self, Kind, OrcaSession};
use super::session_host;
use super::session_memory::{self, SeenSession};
use super::session_process::{ancestor_chain, session_process_chain};
use super::session_records::{self, SessionRecord};
use super::tmux;
use super::wezterm;
use super::window_focus::{self, app_name, SessionHints};
use super::workbuddy_focus::{self, Missing};
#[cfg(windows)]
use super::wt_focus;
use super::{antigravity, antigravity_focus, claude_code, claude_desktop_focus, cursor, cursor_focus, doubao, dsh, opencode, pi, trae, workbuddy, zcode};
use crate::agent_status::env::windows_home_dir;
use fuyu_platform::platform;

const SINGLE_SESSION_TERMINALS: &[&str] = &["cmd", "powershell", "pwsh", "mintty"];

const MAX_ANCESTORS: usize = 4;

pub fn folder_names(cwd: &str) -> (Option<String>, Vec<String>) {
    let mut names = cwd
        .trim_end_matches(['\\', '/'])
        .split(['\\', '/'])
        .filter(|part| !part.is_empty() && !part.ends_with(':'))
        .rev()
        .map(str::to_string);
    let folder = names.next();
    (folder, names.take(MAX_ANCESTORS).collect())
}

pub fn still_running(seen: &SeenSession, started_now: Option<u64>) -> bool {
    started_now.is_some() && seen.started.is_none_or(|started| Some(started) == started_now)
}

fn process_chain(
    is_codex: bool,
    session_id: Option<&str>,
    record: Option<&SessionRecord>,
    seen: Option<&SeenSession>,
    log: &mut Attempt,
) -> Vec<u32> {
    let Some(id) = session_id else {
        return Vec::new();
    };
    if let Some(pid) = record.and_then(SessionRecord::live_pid) {
        let chain = ancestor_chain(pid, &platform::process_tree::parent_process_ids(), platform::process_times::start_time);
        log.note(format!("process=hook({})", chain.len()));
        return chain;
    }
    if let (false, Ok(home_dir)) = (is_codex, windows_home_dir()) {
        let chain = session_process_chain(&home_dir, id);
        if !chain.is_empty() {
            log.note(format!("process=registry({})", chain.len()));
            return chain;
        }
    }
    match seen {
        Some(seen) if still_running(seen, platform::process_times::start_time(seen.pid)) => {
            let chain = ancestor_chain(seen.pid, &platform::process_tree::parent_process_ids(), platform::process_times::start_time);
            log.note(format!("process=remembered({})", chain.len()));
            chain
        }
        Some(_) => {
            log.note("process=ended");
            Vec::new()
        }
        None => {
            log.note("process=unknown");
            Vec::new()
        }
    }
}

struct Lookup<'a> {
    app_dir: Option<&'a Path>,
    record: Option<&'a SessionRecord>,
    provider: &'a str,
    is_codex: bool,
    session_id: Option<&'a str>,
    cwd: Option<&'a str>,
    title: Option<&'a str>,
    antigravity_product: Option<antigravity_focus::Product>,
    listed: Option<&'a OrcaSession>,
}

struct ResolvedChat {
    id: String,
    place: Option<orca::ChatPlace>,
    guessed: bool,
}

fn orca_chat(
    lookup: &Lookup,
    chain: &[u32],
    seen: Option<&SeenSession>,
    log: &mut Attempt,
) -> Option<ResolvedChat> {
    if let Some(listed) = lookup.listed {
        return (listed.kind == Kind::Chat).then(|| {
            log.note("chat=listed");
            ResolvedChat { id: listed.id.clone(), place: None, guessed: false }
        });
    }
    let direct = chain
        .first()
        .and_then(|&pid| orca::chat_of_process(pid))
        .map(|chat| (chat, "process"))
        .or_else(|| lookup.record.and_then(SessionRecord::orca_chat).map(|chat| (chat, "hook")))
        .or_else(|| {
            seen.and_then(|seen| seen.orca_chat.clone())
                .filter(|chat| orca::is_chat_id(chat))
                .map(|chat| (chat, "remembered"))
        })
        .or_else(|| {
            let record = lookup.session_id.zip(lookup.app_dir).and_then(|(id, app_dir)| orca::chat_for(app_dir, id));
            record.map(|chat| (chat, "hook-orca"))
        });
    if let Some((id, source)) = direct {
        log.note(format!("chat={source}"));
        return Some(ResolvedChat { id, place: None, guessed: false });
    }
    if !chain.is_empty() {
        return None;
    }
    if lookup.provider == antigravity::PROVIDER
        && matches!(
            lookup.antigravity_product,
            Some(antigravity_focus::Product::Desktop | antigravity_focus::Product::Ide)
        )
    {
        return None;
    }
    let agents = orca::agent_names_for_provider(lookup.provider);
    let bot = lookup.cwd.and_then(orca::bot_of_folder);
    if agents.is_empty() && bot.is_none() {
        return None;
    }
    let orca_exe = window_focus::open_app_exe(orca::ORCA_APP)?;
    let last_message = lookup.session_id.and_then(orca::session_reply);
    if let Some(bot) = bot {
        let wanted = orca_bots::Wanted { session_id: lookup.session_id, title: lookup.title, last_message: last_message.as_deref() };
        let (id, guessed) = match orca_bots::find(Path::new(&orca_exe), &bot, &wanted, |text| log.note(text)) {
            orca_bots::Search::Matched(id) => (Some(id), false),
            orca_bots::Search::Guessed(id) => (Some(id), true),
            orca_bots::Search::Missed => (None, false),
            orca_bots::Search::NoList => return orca_chat_in_list(lookup, agents, &orca_exe, last_message.as_deref(), log),
        };
        return id.map(|id| ResolvedChat { id, place: None, guessed });
    }
    orca_chat_in_list(lookup, agents, &orca_exe, last_message.as_deref(), log)
}

fn orca_chat_in_list(lookup: &Lookup, agents: &[&str], orca_exe: &str, last_message: Option<&str>, log: &mut Attempt) -> Option<ResolvedChat> {
    let Some(list) = orca::list_agents(Path::new(orca_exe)) else {
        log.note("chat=orca-list-failed");
        return None;
    };
    let Some(place) = orca::find_chat_in_list(&list, agents, lookup.cwd, lookup.title, last_message) else {
        log.note(format!("chat=orca-list-{}", orca::why_no_chat_in_list(&list, agents)));
        return None;
    };
    log.note("chat=orca-list");
    Some(ResolvedChat { id: place.session_id.clone(), place: Some(place), guessed: false })
}

fn orca_handle(lookup: &Lookup, chain: &[u32], seen: Option<&SeenSession>, in_chat: bool, log: &mut Attempt) -> Option<String> {
    let found = |source: &str, handle: Option<String>, log: &mut Attempt| {
        if handle.is_some() {
            log.note(format!("tab={source}"));
        }
        handle
    };
    if let Some(listed) = lookup.listed {
        let pane = listed.pane.as_deref().filter(|_| listed.kind == Kind::Terminal)?;
        let orca_exe = orca::running_exe()?;
        let list = orca::list_terminals(Path::new(&orca_exe))?;
        return found("listed", orca::terminal_in_pane(&list, pane), log);
    }
    if let Some(handle) = found("process", chain.first().and_then(|&pid| orca::terminal_handle_of_process(pid)), log) {
        return Some(handle);
    }
    if let Some(handle) = found("hook", lookup.record.and_then(SessionRecord::orca_handle), log) {
        return Some(handle);
    }
    if let Some(handle) = found("remembered", seen.and_then(|seen| seen.orca_handle.clone()), log) {
        return Some(handle);
    }
    let record = lookup.session_id.zip(lookup.app_dir).and_then(|(id, app_dir)| orca::terminal_handle_for(app_dir, id));
    if let Some(handle) = found("hook-orca", record, log) {
        return Some(handle);
    }
    if !chain.is_empty() || in_chat || !matches!(lookup.provider, "claudeCode" | "codex") {
        return None;
    }
    let orca_exe = window_focus::open_app_exe(orca::ORCA_APP)?;
    let Some(list) = orca::list_terminals(Path::new(&orca_exe)) else {
        log.note("tab=orca-list-failed");
        return None;
    };
    let agent = if lookup.is_codex { "codex" } else { "claude" };
    let by_title = lookup.title.and_then(|title| orca::agent_terminal_titled(&list, agent, title));
    if let Some(handle) = found("orca-title", by_title, log) {
        return Some(handle);
    }
    let by_folder = lookup.cwd.filter(|_| lookup.is_codex).and_then(|cwd| orca::only_agent_terminal(&list, agent, cwd));
    found("orca-folder", by_folder, log)
}

fn provider_apps(
    provider: &str,
    antigravity_product: Option<antigravity_focus::Product>,
    log: &mut Attempt,
) -> Vec<String> {
    match provider {
        antigravity::PROVIDER => {
            if let Some(product) = antigravity_product {
                log.note(format!("product={}", product.label()));
            }
            antigravity_focus::apps_for(antigravity_product)
        }
        workbuddy::PROVIDER => workbuddy_focus::apps(workbuddy::running_app()),
        _ => match provider {
            dsh::PROVIDER => dsh::running_app(),
            opencode::PROVIDER => opencode::running_app(),
            pi::PROVIDER => pi::running_app(),
            cursor::PROVIDER => Some("cursor".to_string()),
            doubao::PROVIDER => Some(doubao::APP.to_string()),
            trae::PROVIDER => Some(trae::APP.to_string()),
            trae::CN_PROVIDER => Some(trae::CN_APP.to_string()),
            zcode::PROVIDER => Some(zcode::APP.to_string()),
            _ => None,
        }
        .into_iter()
        .collect(),
    }
}

#[derive(Default)]
pub struct FocusSteps {
    pub has_chain: bool,
    pub orca_switched: bool,
    pub wezterm_selected: bool,
    pub tmux_selected: bool,
    pub mac_tab: Option<bool>,
    pub wt_selected: bool,
    pub antigravity_selected: bool,
    pub editor_sent: bool,
    pub app_link_sent: bool,
}

pub fn is_exact_focus(app: &str, steps: &FocusSteps) -> bool {
    steps.orca_switched
        || steps.app_link_sent
        || steps.antigravity_selected
        || steps.wezterm_selected
        || steps.wt_selected
        || steps.editor_sent
        || steps.mac_tab == Some(true)
        || (steps.tmux_selected && steps.mac_tab != Some(false))
        || (SINGLE_SESSION_TERMINALS.contains(&app) && steps.has_chain)
        || (cfg!(windows) && app == "alacritty" && steps.has_chain)
}

#[cfg(target_os = "macos")]
fn session_tty(chain: &[u32], tmux_target: Option<&tmux::TmuxTarget>) -> Option<String> {
    let override_tty = tmux_target.and_then(|target| target.client_tty.as_deref());
    window_focus::session_tty(chain, override_tty)
}

#[cfg(not(target_os = "macos"))]
fn session_tty(_chain: &[u32], _tmux_target: Option<&tmux::TmuxTarget>) -> Option<String> {
    None
}

fn ask_orca(orca_exe: Option<&str>, ask: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
    orca_exe.map_or_else(|| Err("no-cli".to_string()), |orca_exe| ask(Path::new(orca_exe)))
}

fn note_answer(log: &mut Attempt, step: &str, answer: Result<(), String>) -> bool {
    match &answer {
        Ok(()) => log.note(format!("{step}=opened")),
        Err(code) => log.note(format!("{step}=failed({code})")),
    }
    answer.is_ok()
}

fn reached_bot_chat(log: &mut Attempt, answer: Result<(), String>, chat: &ResolvedChat) -> bool {
    note_answer(log, "bot-chat", answer) && !chat.guessed
}

pub struct Focused {
    pub found: bool,
    pub exact: bool,
    pub focused_app: Option<(String, String)>,
    pub missing_extension: Option<String>,
    pub missing: Option<Missing>,
}

fn open_workbuddy_session(session_id: Option<&str>, log: &mut Attempt) -> bool {
    let home_dir = windows_home_dir().ok();
    let Some(link) = session_id.zip(home_dir).and_then(|(id, home)| workbuddy_focus::session_link(&home, id)) else {
        return false;
    };
    let sent = workbuddy_focus::open_session(&link);
    log.note(if sent { "app-link=sent" } else { "app-link=failed" });
    sent
}

fn open_cursor_session(has_terminal: bool, session_id: Option<&str>, log: &mut Attempt) -> bool {
    let Some(link) = cursor_focus::link_for(has_terminal, session_id) else {
        return false;
    };
    let sent = workbuddy_focus::open_session(&link);
    log.note(if sent { "app-link=sent" } else { "app-link=failed" });
    sent
}

fn open_claude_desktop_session(session_id: Option<&str>, log: &mut Attempt) -> bool {
    let home_dir = windows_home_dir().ok();
    let Some(link) = session_id.zip(home_dir).and_then(|(id, home)| claude_desktop_focus::link_for(&home, id)) else {
        return false;
    };
    let sent = workbuddy_focus::open_session(&link);
    log.note(if sent { "app-link=sent" } else { "app-link=failed" });
    sent
}

fn wake_workbuddy(hints: &SessionHints, prefer_apps: &[String], link_sent: bool, log: &mut Attempt) -> Option<window_focus::FocusedWindow> {
    let mut sent = false;
    let found = workbuddy_focus::wake_and_find(
        || {
            sent = link_sent || workbuddy_focus::wake_main_window();
            sent
        },
        || window_focus::focus_session_window(hints, &[], prefer_apps),
        workbuddy_focus::wait_for_window,
    );
    if sent {
        log.note(if found.is_some() { "wake=shown" } else { "wake=no-window" });
    }
    found
}

#[cfg(windows)]
fn console_host_window(chain: &[u32], log: &mut Attempt) -> Option<window_focus::FocusedWindow> {
    let found = wt_focus::focus_host(chain);
    if found.is_some() {
        log.note("wt-window=console");
    }
    found
}

#[cfg(not(windows))]
fn console_host_window(_chain: &[u32], _log: &mut Attempt) -> Option<window_focus::FocusedWindow> {
    None
}

fn chat_outcome_note(outcome: orca_focus::ChatFocusOutcome) -> &'static str {
    match outcome {
        orca_focus::ChatFocusOutcome::Selected => "chat=selected",
        orca_focus::ChatFocusOutcome::WorktreeActivatedOnly => "chat=worktree",
        orca_focus::ChatFocusOutcome::NotFound => "chat=not-found",
    }
}

fn select_orca_workspace_chat(
    focused: &window_focus::FocusedWindow,
    orca_path: Option<&Path>,
    resolved: ResolvedChat,
    log: &mut Attempt,
) -> bool {
    if let Some(place) = resolved.place {
        let outcome = orca_focus::select_chat(focused, orca_path, &place);
        let selected = outcome == orca_focus::ChatFocusOutcome::Selected;
        if selected {
            orca::remember_chat_place(&resolved.id, &place);
        }
        log.note(chat_outcome_note(outcome));
        return selected;
    }
    if let Some(cached) = orca::cached_chat_place(&resolved.id) {
        if orca_focus::select_chat(focused, orca_path, &cached) == orca_focus::ChatFocusOutcome::Selected {
            log.note("chat=selected-cached");
            return true;
        }
        orca::forget_chat_place(&resolved.id);
    }
    let Some(place) = orca_path.and_then(|exe| orca::chat_place(exe, &resolved.id)) else {
        log.note("chat=closed");
        return false;
    };
    let outcome = orca_focus::select_chat(focused, orca_path, &place);
    let selected = outcome == orca_focus::ChatFocusOutcome::Selected;
    if selected {
        orca::remember_chat_place(&resolved.id, &place);
    }
    log.note(chat_outcome_note(outcome));
    selected
}

pub fn focus_session(
    app_dir: Option<&Path>,
    provider: &str,
    cwd: Option<&str>,
    title: Option<&str>,
    session_id: Option<&str>,
) -> Focused {
    let is_codex = provider == "codex";
    let session_id = session_id.filter(|id| !id.is_empty());
    let mut log = Attempt::new(provider, session_id);
    let seen = session_id.and_then(|id| session_memory::get(app_dir, id));
    let record = session_id.zip(app_dir).and_then(|(id, dir)| session_records::read(dir, id));
    if record.is_some() {
        log.note("record=yes");
    }
    let mut chain = process_chain(is_codex, session_id, record.as_ref(), seen.as_ref(), &mut log);
    let tmux_target = tmux::resolve(&chain);
    if let Some(target) = &tmux_target {
        log.note("tmux=pane");
        for &pid in &target.client_chain {
            if !chain.contains(&pid) {
                chain.push(pid);
            }
        }
    }
    let tty = session_tty(&chain, tmux_target.as_ref());
    let antigravity_product = (provider == antigravity::PROVIDER)
        .then(|| app_dir.zip(session_id).and_then(|(dir, id)| antigravity_focus::session_product(dir, id)))
        .flatten();
    let listed = session_id.and_then(orca_sessions::listed);
    let lookup = Lookup {
        app_dir,
        record: record.as_ref(),
        provider,
        is_codex,
        session_id,
        cwd,
        title,
        antigravity_product,
        listed: listed.as_ref(),
    };
    let chat = orca_chat(&lookup, &chain, seen.as_ref(), &mut log);
    let orca_bot = cwd.and_then(orca::bot_of_folder);
    let handle = orca_handle(&lookup, &chain, seen.as_ref(), chat.is_some() || orca_bot.is_some(), &mut log);
    if provider == cursor::PROVIDER && open_cursor_session(!chain.is_empty() || handle.is_some() || listed.is_some(), session_id, &mut log) {
        log.finish(app_dir, "app link sent");
        return Focused { found: true, exact: true, focused_app: None, missing_extension: None, missing: None };
    }

    let remembered_app = seen.as_ref().and_then(|seen| seen.host_exe.as_deref()).map(app_name);
    let prefer_apps: Vec<String> = match if handle.is_some() || chat.is_some() || orca_bot.is_some() || listed.is_some() { Some(orca::ORCA_APP.to_string()) } else { remembered_app } {
        Some(app) => vec![app],
        None => provider_apps(provider, antigravity_product, &mut log),
    };
    if !prefer_apps.is_empty() {
        log.note(format!("prefer={}", prefer_apps.join("|")));
    }
    let (folder, ancestors) = cwd.map(folder_names).unwrap_or_default();
    let hints = SessionHints { folder: folder.as_deref(), ancestors: &ancestors, title, is_codex };
    let is_workbuddy = provider == workbuddy::PROVIDER;
    let is_doubao = provider == doubao::PROVIDER;
    let workbuddy_link_sent = is_workbuddy && open_workbuddy_session(session_id, &mut log);
    let mut steps = FocusSteps { has_chain: !chain.is_empty(), app_link_sent: workbuddy_link_sent, ..FocusSteps::default() };
    let focused = if is_doubao {
        doubao::focus_session_window(title)
    } else {
        None
    }
    .or_else(|| console_host_window(&chain, &mut log))
    .or_else(|| window_focus::focus_session_window(&hints, &chain, &prefer_apps))
    .or_else(|| {
        steps.wezterm_selected = wezterm::activate_pane(None, tty.as_deref(), title);
        steps.wezterm_selected.then(|| window_focus::focus_session_window(&hints, &chain, &wezterm::prefer_apps()))?
    });
    if steps.wezterm_selected {
        log.note("wezterm-tab=selected");
    }
    let focused = focused.or_else(|| is_workbuddy.then(|| wake_workbuddy(&hints, &prefer_apps, workbuddy_link_sent, &mut log))?);
    let app_link_sent = workbuddy_link_sent || (provider == claude_code::PROVIDER && open_claude_desktop_session(session_id, &mut log));
    steps.app_link_sent = app_link_sent;
    let Some(focused) = focused else {
        if app_link_sent {
            log.finish(app_dir, "app link sent, window not up yet");
            return Focused { found: true, exact: true, focused_app: None, missing_extension: None, missing: None };
        }
        let missing = if is_workbuddy {
            Some(Missing::of(workbuddy::app_running()))
        } else if is_doubao {
            Some(Missing::of(doubao::app_running()))
        } else {
            None
        };
        if let Some(missing) = missing {
            log.note(format!("missing={}", missing.reason()));
        }
        let summary = window_focus::visible_candidate_summary();
        if !summary.is_empty() {
            log.note(format!("candidates={summary}"));
        }
        log.finish(app_dir, "not found");
        return Focused { found: false, exact: false, focused_app: None, missing_extension: None, missing };
    };
    log.note(format!("window={}", focused.app));
    #[cfg(target_os = "macos")]
    if focused.window_raised {
        log.note("ax-window=raised");
    }
    let focused_exe = platform::process::image_path(focused.process_id);
    if let Some(handle) = handle.filter(|_| focused.app == orca::ORCA_APP) {
        let answer = ask_orca(focused_exe.as_deref(), |orca_exe| orca::switch_terminal(orca_exe, &handle));
        steps.orca_switched = note_answer(&mut log, "switch", answer);
    } else if focused.app == orca::ORCA_APP && (chat.is_some() || orca_bot.is_some()) {
        if let Some((bot, found)) = orca_bot.as_deref().zip(chat.as_ref()) {
            let answer = ask_orca(focused_exe.as_deref(), |orca_exe| orca::open_bot_chat(orca_exe, bot, &found.id));
            steps.orca_switched = reached_bot_chat(&mut log, answer, found);
        } else if let Some(resolved) = chat {
            let orca_path = focused_exe.as_deref().map(Path::new);
            steps.orca_switched = select_orca_workspace_chat(&focused, orca_path, resolved, &mut log);
        } else {
            log.note("chat=window");
        }
    }
    if wezterm::is_app(&focused.app) && !steps.wezterm_selected {
        steps.wezterm_selected = wezterm::activate_pane(focused_exe.as_deref().map(Path::new), tty.as_deref(), title);
        log.note(if steps.wezterm_selected { "wezterm-tab=selected" } else { "wezterm-tab=none" });
    }
    if let Some(target) = &tmux_target {
        steps.tmux_selected = tmux::select(target);
        log.note(if steps.tmux_selected { "tmux=selected" } else { "tmux=none" });
    }
    #[cfg(target_os = "macos")]
    {
        let override_tty = tmux_target.as_ref().and_then(|target| target.client_tty.as_deref());
        steps.mac_tab = window_focus::select_mac_terminal_tab(&focused, &chain, override_tty);
        if let Some(selected) = steps.mac_tab {
            log.note(if selected { "mac-tab=selected" } else { "mac-tab=none" });
        }
    }
    #[cfg(windows)]
    if focused.app == window_focus::WINDOWS_TERMINAL {
        steps.wt_selected = wt_focus::select_tab(&focused, title, &chain);
        log.note(if steps.wt_selected { "wt-tab=selected" } else { "wt-tab=none" });
    }
    if let Some(id) = session_id.filter(|_| provider == antigravity::PROVIDER && antigravity_focus::is_desktop_app(&focused.app)) {
        steps.antigravity_selected = antigravity_focus::select_session(&focused, id, folder.as_deref());
        log.note(if steps.antigravity_selected {
            "antigravity-session=selected"
        } else {
            "antigravity-session=none"
        });
    }
    let mut missing_extension = None;
    let is_native_trae = matches!(provider, trae::PROVIDER | trae::CN_PROVIDER);
    if !is_native_trae && !steps.antigravity_selected {
        if let (true, Ok(home_dir)) = (focused.in_front, windows_home_dir()) {
            let shown = editor_terminal::show_session_terminal(&home_dir, &focused.app, &chain, title);
            match shown {
                Some(EditorTerminal::Sent) => {
                    steps.editor_sent = true;
                    log.note("editor-terminal=sent");
                }
                Some(EditorTerminal::NoExtension) => {
                    log.note("editor-terminal=no-extension");
                    missing_extension = Some(focused.app.clone());
                }
                Some(EditorTerminal::Failed) => log.note("editor-terminal=failed"),
                None => {}
            }
        }
    }
    let exact = is_exact_focus(&focused.app, &steps);
    let display_name = session_host::app_display_name(&focused.app, focused_exe.as_deref());
    log.finish(app_dir, if focused.in_front { "focused" } else { "found, flashed (Windows kept it behind)" });
    Focused {
        found: true,
        exact,
        focused_app: Some((focused.app, display_name)),
        missing_extension,
        missing: None,
    }
}

#[cfg(windows)]
fn foreground_process_id() -> u32 {
    fuyu_platform::win32::process::window_process_id(fuyu_platform::win32::window::foreground_window())
}

#[cfg(target_os = "macos")]
fn foreground_process_id() -> u32 {
    fuyu_platform::macos::apps::frontmost_pid().and_then(|pid| u32::try_from(pid).ok()).unwrap_or(0)
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRef {
    pub provider: String,
    pub session_id: String,
}

pub fn session_belongs_to_orca_record(
    record: Option<&SessionRecord>,
    seen: Option<&SeenSession>,
    in_orca_chats: bool,
) -> bool {
    in_orca_chats
        || record.is_some_and(|record| record.orca_chat().is_some() || record.orca_handle().is_some())
        || seen.is_some_and(|seen| {
            seen.orca_chat.as_deref().is_some_and(orca::is_chat_id)
                || seen.orca_handle.as_deref().is_some_and(orca::is_terminal_handle)
                || seen.host_exe.as_deref().is_some_and(|exe| app_name(exe) == orca::ORCA_APP)
        })
}

pub fn sessions_in_front(app_dir: Option<&Path>, sessions: &[SessionRef]) -> Vec<String> {
    let front = foreground_process_id();
    let front_app = platform::process::image_path(front).map(|path| app_name(&path));
    if front == 0 || front_app.as_deref().is_none_or(|app| window_focus::NOT_SESSION_HOSTS.contains(&app)) {
        return Vec::new();
    }
    let front_is_orca = front_app.as_deref() == Some(orca::ORCA_APP);
    let orca_chats = front_is_orca
        .then(|| app_dir.map(orca::chat_records_map))
        .flatten()
        .unwrap_or_default();
    sessions
        .iter()
        .filter(|session| {
            if session.provider == super::doubao::PROVIDER && front_app.as_deref() == Some(super::doubao::APP) {
                return true;
            }
            let id = session.session_id.as_str();
            let mut log = Attempt::new(&session.provider, Some(id));
            let seen = session_memory::get(app_dir, id);
            let record = app_dir.and_then(|dir| session_records::read(dir, id));
            let chain = process_chain(session.provider == "codex", Some(id), record.as_ref(), seen.as_ref(), &mut log);
            if chain.contains(&front) {
                return true;
            }
            if !front_is_orca {
                return false;
            }
            session_belongs_to_orca_record(record.as_ref(), seen.as_ref(), orca_chats.contains_key(id) || orca_sessions::listed(id).is_some())
                || chain.first().is_some_and(|&pid| {
                    orca::chat_of_process(pid).is_some() || orca::terminal_handle_of_process(pid).is_some()
                })
        })
        .map(|session| session.session_id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{ask_orca, is_exact_focus, note_answer, provider_apps, reached_bot_chat, session_belongs_to_orca_record, FocusSteps, ResolvedChat};
    use super::super::{focus_log::Attempt, session_memory::SeenSession, session_records::SessionRecord, zcode};

    #[test]
    fn distinguishes_exact_tab_focus_from_window_only_focus() {
        assert!(!is_exact_focus("antigravity", &FocusSteps { has_chain: true, ..FocusSteps::default() }));
        assert!(is_exact_focus("antigravity", &FocusSteps { antigravity_selected: true, ..FocusSteps::default() }));
        assert!(!is_exact_focus("claude", &FocusSteps { has_chain: true, ..FocusSteps::default() }));
        assert!(!is_exact_focus("codex", &FocusSteps { has_chain: true, ..FocusSteps::default() }));
        assert!(!is_exact_focus("ghostty", &FocusSteps { has_chain: true, mac_tab: Some(false), ..FocusSteps::default() }));
        assert!(is_exact_focus("ghostty", &FocusSteps { has_chain: true, mac_tab: Some(true), ..FocusSteps::default() }));
        assert!(is_exact_focus("alacritty", &FocusSteps { has_chain: true, tmux_selected: true, mac_tab: None, ..FocusSteps::default() }));
        assert!(!is_exact_focus("ghostty", &FocusSteps { has_chain: true, tmux_selected: true, mac_tab: Some(false), ..FocusSteps::default() }));
        assert!(is_exact_focus("orca", &FocusSteps { orca_switched: true, ..FocusSteps::default() }));
        assert!(is_exact_focus("wezterm", &FocusSteps { wezterm_selected: true, ..FocusSteps::default() }));
        assert!(is_exact_focus("windowsterminal", &FocusSteps { wt_selected: true, ..FocusSteps::default() }));
        assert!(is_exact_focus("cursor", &FocusSteps { editor_sent: true, ..FocusSteps::default() }));
        assert!(is_exact_focus("workbuddy ai", &FocusSteps { app_link_sent: true, ..FocusSteps::default() }));
        assert!(is_exact_focus("pwsh", &FocusSteps { has_chain: true, ..FocusSteps::default() }));
        assert!(!is_exact_focus("pwsh", &FocusSteps::default()));
    }

    #[test]
    fn a_jump_orca_refused_is_logged_with_its_code_and_never_exact() {
        let mut log = Attempt::new("claudeCode", Some("s1"));
        let refused = ask_orca(Some("orca.exe"), |_| Err("runtime_unavailable".to_string()));
        let steps = FocusSteps { has_chain: true, orca_switched: note_answer(&mut log, "bot-chat", refused), ..FocusSteps::default() };
        assert!(!is_exact_focus("orca", &steps));
        assert!(!note_answer(&mut log, "switch", ask_orca(None, |_| Ok(()))));
        assert!(note_answer(&mut log, "bot-chat", ask_orca(Some("orca.exe"), |_| Ok(()))));
        let line = log.line("focused");
        assert!(line.contains("bot-chat=failed(runtime_unavailable), switch=failed(no-cli), bot-chat=opened"), "{line}");
    }

    #[test]
    fn a_guessed_bot_chat_that_opened_is_not_an_exact_jump() {
        let mut log = Attempt::new("claudeCode", Some("s1"));
        let mut exact = |guessed| {
            let chat = ResolvedChat { id: "chat-1".to_string(), place: None, guessed };
            is_exact_focus("orca", &FocusSteps { orca_switched: reached_bot_chat(&mut log, Ok(()), &chat), ..FocusSteps::default() })
        };
        assert!(exact(false));
        assert!(!exact(true));
        assert!(log.line("focused").contains("bot-chat=opened, bot-chat=opened"));
    }

    #[test]
    fn recognizes_orca_sessions_when_orca_is_in_front() {
        assert!(!session_belongs_to_orca_record(None, None, false));
        assert!(session_belongs_to_orca_record(None, None, true));
        let with_chat = SessionRecord { orca_chat: Some("e11360bf".to_string()), ..SessionRecord::default() };
        assert!(session_belongs_to_orca_record(Some(&with_chat), None, false));
        let seen_orca = SeenSession {
            pid: 1,
            started: None,
            host_exe: Some("/Applications/Orca.app/Contents/MacOS/Orca".to_string()),
            orca_handle: None,
            orca_chat: None,
            seen_at: 0,
        };
        assert!(session_belongs_to_orca_record(None, Some(&seen_orca), false));
        let seen_other = SeenSession {
            pid: 1,
            started: None,
            host_exe: Some("/Applications/Claude.app/Contents/MacOS/Claude".to_string()),
            orca_handle: None,
            orca_chat: None,
            seen_at: 0,
        };
        assert!(!session_belongs_to_orca_record(None, Some(&seen_other), false));
    }

    #[test]
    fn resolves_zcode_and_doubao_as_preferred_provider_apps() {
        let mut log = Attempt::new(zcode::PROVIDER, Some("sess_1"));
        assert_eq!(provider_apps(zcode::PROVIDER, None, &mut log), vec![zcode::APP.to_string()]);
        let mut doubao_log = Attempt::new(super::super::doubao::PROVIDER, Some("doubao-1"));
        assert_eq!(
            provider_apps(super::super::doubao::PROVIDER, None, &mut doubao_log),
            vec![super::super::doubao::APP.to_string()]
        );
    }
}

use crate::agent_status::command_flags::{CommandExt, CREATE_NO_WINDOW};
use std::{
    env,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};

use super::{
    interrupt, terminal_session,
    vscode_bridge::{self, VscodeBridgeTarget},
    ControlProbe, ControlSendResult,
};
use crate::agent_approval::can_approve_provider;
use crate::agent_status::{
    antigravity, antigravity_focus, focus, host, session_memory, session_process, session_records,
    sessions::AgentSessionSummary, tmux, transcript, wezterm, window_focus,
};
use fuyu_platform::platform;

const SUMMARY_WINDOW_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const SPAWN_VERIFY_WAIT: Duration = Duration::from_millis(120);

const CLAUDE_EFFORTS: &[&str] = &["low", "medium", "high", "max"];
const CODEX_EFFORTS: &[&str] = &["low", "medium", "high", "xhigh"];
const AGY_EFFORTS: &[&str] = &["none", "low", "medium", "high", "xhigh", "max"];
const CLAUDE_PERMISSION_MODES: &[&str] = &["default", "acceptEdits", "plan"];

pub(super) enum L1Channel {
    Tmux(tmux::TmuxTarget),
    Wezterm(wezterm::WeztermTarget),
    Vscode(VscodeBridgeTarget),
    ClaudeCli {
        cli: PathBuf,
        cwd: PathBuf,
        session_id: String,
    },
    CodexCli {
        cli: PathBuf,
        cwd: PathBuf,
        session_id: String,
    },
    AgyCli {
        cli: PathBuf,
        cwd: PathBuf,
        session_id: String,
    },
}

impl L1Channel {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::Tmux(_) => "tmux",
            Self::Wezterm(_) => "wezterm",
            Self::Vscode(_) => "vscode",
            Self::ClaudeCli { .. } => "claude-cli",
            Self::CodexCli { .. } => "codex-cli",
            Self::AgyCli { .. } => "agy-cli",
        }
    }

    pub(super) fn effort_options(&self) -> Option<Vec<String>> {
        match self {
            Self::ClaudeCli { .. } => Some(CLAUDE_EFFORTS.iter().map(|s| (*s).to_string()).collect()),
            Self::CodexCli { .. } => Some(CODEX_EFFORTS.iter().map(|s| (*s).to_string()).collect()),
            Self::AgyCli { .. } => Some(AGY_EFFORTS.iter().map(|s| (*s).to_string()).collect()),
            Self::Tmux(_) | Self::Wezterm(_) | Self::Vscode(_) => None,
        }
    }

    pub(super) fn permission_modes(&self) -> Option<Vec<String>> {
        match self {
            Self::ClaudeCli { .. } | Self::AgyCli { .. } => {
                Some(CLAUDE_PERMISSION_MODES.iter().map(|s| (*s).to_string()).collect())
            }
            _ => None,
        }
    }
}

#[derive(Clone)]
pub(super) struct SessionContext {
    pub(super) cwd: Option<String>,
    pub(super) title: Option<String>,
    pub(super) host_app: Option<String>,
    pub(super) host_exe: Option<String>,
    pub(super) running: bool,
    pub(super) chain: Vec<u32>,
    pub(super) tty: Option<String>,
    pub(super) wezterm_pane_env: Option<String>,
    pub(super) remote: bool,
    pub(super) antigravity_product: Option<antigravity_focus::Product>,
    pub(super) phase: Option<&'static str>,
    pub(super) closed: bool,
}

pub(super) fn is_safe_model_arg(model: &str) -> bool {
    let trimmed = model.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 128
        && !trimmed.starts_with('-')
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':'))
}

pub(super) fn is_safe_effort_arg(effort: &str) -> bool {
    let trimmed = effort.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 32
        && !trimmed.starts_with('-')
        && trimmed.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

pub(super) fn is_permission_mode(mode: &str) -> bool {
    CLAUDE_PERMISSION_MODES.contains(&mode)
}

#[cfg(test)]
pub(super) fn allowed_efforts_for_channel(channel: &str) -> &'static [&'static str] {
    match channel {
        "claude-cli" => CLAUDE_EFFORTS,
        "codex-cli" => CODEX_EFFORTS,
        "agy-cli" => AGY_EFFORTS,
        _ => &[],
    }
}

pub(super) fn sanitize_prompt_text(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n").trim_end_matches('\n').to_string()
}

pub(super) fn build_claude_resume_args(
    session_id: &str,
    text: &str,
    effort: Option<&str>,
    model: Option<&str>,
    permission_mode: Option<&str>,
) -> Result<Vec<String>, &'static str> {
    if !transcript::valid_session_id(session_id) || session_id.starts_with("local_") {
        return Err("INVALID_SESSION");
    }
    let prompt = sanitize_prompt_text(text);
    if prompt.trim().is_empty() {
        return Err("EMPTY_PROMPT");
    }
    let mut args: Vec<String> = ["--resume", session_id, "-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"]
        .iter()
        .map(|item| (*item).to_string())
        .collect();
    if let Some(mode) = permission_mode.map(str::trim).filter(|m| !m.is_empty()) {
        if !CLAUDE_PERMISSION_MODES.contains(&mode) {
            return Err("INVALID_PERMISSION_MODE");
        }
        args.push("--permission-mode".to_string());
        args.push(mode.to_string());
    }
    if let Some(model) = model.map(str::trim).filter(|m| !m.is_empty()) {
        if !is_safe_model_arg(model) {
            return Err("INVALID_MODEL");
        }
        args.push("--model".to_string());
        args.push(model.to_string());
    }
    if let Some(effort) = effort.map(str::trim).filter(|e| !e.is_empty()) {
        let lower = effort.to_ascii_lowercase();
        if !CLAUDE_EFFORTS.contains(&lower.as_str()) {
            return Err("INVALID_EFFORT");
        }
        args.push("--effort".to_string());
        args.push(lower);
    }
    Ok(args)
}

pub(super) fn build_codex_resume_args(
    session_id: &str,
    text: &str,
    effort: Option<&str>,
    model: Option<&str>,
) -> Result<Vec<String>, &'static str> {
    if !transcript::valid_session_id(session_id) {
        return Err("INVALID_SESSION");
    }
    let prompt = sanitize_prompt_text(text);
    if prompt.trim().is_empty() {
        return Err("EMPTY_PROMPT");
    }
    let mut args = vec!["exec".to_string(), "resume".to_string()];
    if let Some(model) = model.map(str::trim).filter(|m| !m.is_empty()) {
        if !is_safe_model_arg(model) {
            return Err("INVALID_MODEL");
        }
        args.push("--model".to_string());
        args.push(model.to_string());
    }
    if let Some(effort) = effort.map(str::trim).filter(|e| !e.is_empty()) {
        let lower = effort.to_ascii_lowercase();
        if !CODEX_EFFORTS.contains(&lower.as_str()) {
            return Err("INVALID_EFFORT");
        }
        args.push("-c".to_string());
        args.push(format!("model_reasoning_effort={lower}"));
    }
    args.push("--".to_string());
    args.push(session_id.to_string());
    args.push("-".to_string());
    Ok(args)
}

pub(super) fn build_agy_resume_args(
    session_id: &str,
    text: &str,
    effort: Option<&str>,
    model: Option<&str>,
    permission_mode: Option<&str>,
) -> Result<Vec<String>, &'static str> {
    if !transcript::valid_session_id(session_id) {
        return Err("INVALID_SESSION");
    }
    let prompt = sanitize_prompt_text(text);
    if prompt.trim().is_empty() {
        return Err("EMPTY_PROMPT");
    }
    let mut args = vec![
        "--conversation".to_string(),
        session_id.to_string(),
        "--output-format".to_string(),
        "stream-json".to_string(),
    ];
    if let Some(mode) = permission_mode.map(str::trim).filter(|m| !m.is_empty()) {
        match mode {
            "default" => {}
            "acceptEdits" => {
                args.push("--mode".to_string());
                args.push("accept-edits".to_string());
            }
            "plan" => {
                args.push("--mode".to_string());
                args.push("plan".to_string());
            }
            _ => return Err("INVALID_PERMISSION_MODE"),
        }
    }
    if let Some(model) = model.map(str::trim).filter(|m| !m.is_empty()) {
        if !is_safe_model_arg(model) {
            return Err("INVALID_MODEL");
        }
        args.push("--model".to_string());
        args.push(model.to_string());
    }
    if let Some(effort) = effort.map(str::trim).filter(|e| !e.is_empty()) {
        let lower = effort.to_ascii_lowercase();
        if !is_safe_effort_arg(&lower) || !AGY_EFFORTS.contains(&lower.as_str()) {
            return Err("INVALID_EFFORT");
        }
        args.push("--effort".to_string());
        args.push(lower);
    }
    args.push(format!("-p={prompt}"));
    Ok(args)
}

const VSCODE_FAMILY_EDITORS: &[&str] = &[
    "visual studio code",
    "visual studio code - insiders",
    "code",
    "code - insiders",
    "cursor",
    "windsurf",
    "vscodium",
    "trae",
    "trae cn",
    "kiro",
];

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

pub(super) fn l3_reason_code(
    provider: &str,
    session_id: &str,
    host_app: Option<&str>,
    host_exe: Option<&str>,
    has_chain: bool,
    remote: bool,
    antigravity_product: Option<antigravity_focus::Product>,
) -> &'static str {
    if remote {
        return "UNSUPPORTED";
    }
    if has_chain
        && !is_gui_provider(provider, session_id, antigravity_product)
        && is_vscode_family_editor(host_app, host_exe)
    {
        return "NEEDS_IDE_EXTENSION";
    }
    if is_gui_session_with_product(provider, session_id, host_app, antigravity_product) {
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

#[cfg(target_os = "macos")]
fn accessibility_trusted() -> bool {
    super::claude_desktop_ax::trusted()
}

#[cfg(not(target_os = "macos"))]
fn accessibility_trusted() -> bool {
    true
}

#[cfg(test)]
pub(super) fn is_gui_session(provider: &str, session_id: &str, host_app: Option<&str>) -> bool {
    is_gui_session_with_product(provider, session_id, host_app, None)
}

pub(super) fn is_gui_session_with_product(
    provider: &str,
    session_id: &str,
    host_app: Option<&str>,
    antigravity_product: Option<antigravity_focus::Product>,
) -> bool {
    if is_gui_provider(provider, session_id, antigravity_product) {
        return true;
    }
    if let Some(app) = host_app {
        let lower = app.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "claude" | "codex" | "antigravity" | "antigravity ide" | "workbuddy" | "cursor" | "dsh" | "deepseek harness"
        ) {
            return true;
        }
    }
    false
}

fn find_cli_binary(home_dir: &Path, name: &str) -> Option<PathBuf> {
    let candidates: Vec<&str> = if cfg!(windows) {
        match name {
            "claude" => vec!["claude.exe", "claude.cmd", "claude"],
            "codex" => vec!["codex.exe", "codex.cmd", "codex"],
            "agy" => vec!["agy.exe", "agy.cmd", "agy"],
            _ => vec![name],
        }
    } else {
        vec![name]
    };
    let mut dirs: Vec<PathBuf> = env::var_os("PATH")
        .into_iter()
        .flat_map(|value| env::split_paths(&value).collect::<Vec<_>>())
        .collect();
    if cfg!(not(windows)) {
        dirs.push(home_dir.join(".local").join("bin"));
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
    }
    for dir in dirs {
        for candidate in &candidates {
            let path = dir.join(candidate);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

fn resolve_process_chain(
    home_dir: &Path,
    app_dir: &Path,
    provider: &str,
    session_id: &str,
) -> Vec<u32> {
    let record = session_records::read(app_dir, session_id);
    if let Some(pid) = record.as_ref().and_then(session_records::SessionRecord::live_pid) {
        return session_process::ancestor_chain(
            pid,
            &platform::process_tree::parent_process_ids(),
            platform::process_times::start_time,
        );
    }
    if provider != "codex" {
        let chain = session_process::session_process_chain(home_dir, session_id);
        if !chain.is_empty() {
            return chain;
        }
    }
    if let Some(seen) = session_memory::get(Some(app_dir), session_id) {
        if focus::still_running(&seen, platform::process_times::start_time(seen.pid)) {
            return session_process::ancestor_chain(
                seen.pid,
                &platform::process_tree::parent_process_ids(),
                platform::process_times::start_time,
            );
        }
    }
    Vec::new()
}

pub(super) fn find_summary(
    home_dir: &Path,
    app_dir: &Path,
    agent_dir: &Path,
    provider: &str,
    session_id: &str,
) -> Option<AgentSessionSummary> {
    host::local_and_remote(home_dir, app_dir, agent_dir, SUMMARY_WINDOW_MS)
        .into_iter()
        .find(|item| item.provider == provider && item.session_id == session_id)
}

#[cfg(target_os = "macos")]
fn chain_tty(chain: &[u32]) -> Option<String> {
    chain.iter().find_map(|&pid| fuyu_platform::macos::proc_info::tty_path(pid))
}

#[cfg(not(target_os = "macos"))]
fn chain_tty(_chain: &[u32]) -> Option<String> {
    None
}

pub(super) fn resolve_context(
    home_dir: &Path,
    app_dir: &Path,
    agent_dir: &Path,
    provider: &str,
    session_id: &str,
) -> SessionContext {
    let summary = find_summary(home_dir, app_dir, agent_dir, provider, session_id);
    let chain = resolve_process_chain(home_dir, app_dir, provider, session_id);
    let tty = chain_tty(&chain);
    let wezterm_pane_env = chain
        .iter()
        .find_map(|&pid| platform::process_env::environment_variable(pid, "WEZTERM_PANE"))
        .filter(|value| !value.trim().is_empty());
    let host_exe = summary
        .as_ref()
        .and_then(|item| item.host.as_ref())
        .and_then(|item| item.exe.clone())
        .or_else(|| {
            session_memory::get(Some(app_dir), session_id).and_then(|seen| seen.host_exe)
        });
    let host_app = summary
        .as_ref()
        .and_then(|item| item.host.as_ref())
        .map(|item| item.name.clone())
        .or_else(|| host_exe.as_deref().map(window_focus::app_name));
    let running = !chain.is_empty()
        || summary
            .as_ref()
            .is_some_and(|item| matches!(item.phase, "running" | "waiting") && !item.closed);
    let antigravity_product = (provider == antigravity::PROVIDER)
        .then(|| {
            antigravity_focus::session_product(agent_dir, session_id).or_else(|| {
                (app_dir != agent_dir)
                    .then(|| antigravity_focus::session_product(app_dir, session_id))
                    .flatten()
            })
        })
        .flatten();
    SessionContext {
        cwd: summary.as_ref().and_then(|item| item.cwd.clone()),
        title: summary.as_ref().and_then(|item| item.title.clone()),
        host_app,
        host_exe,
        running,
        chain,
        tty,
        wezterm_pane_env,
        remote: summary.as_ref().is_some_and(|item| item.remote_host.is_some()),
        antigravity_product,
        phase: summary.as_ref().map(|item| item.phase),
        closed: summary.as_ref().is_some_and(|item| item.closed),
    }
}

pub(super) fn resolve_l1_channel(
    home_dir: &Path,
    provider: &str,
    session_id: &str,
    ctx: &SessionContext,
) -> Option<L1Channel> {
    resolve_l1_channel_with(home_dir, provider, session_id, ctx, find_cli_binary)
}

pub(super) fn resolve_l1_channel_with(
    home_dir: &Path,
    provider: &str,
    session_id: &str,
    ctx: &SessionContext,
    find_cli: impl Fn(&Path, &str) -> Option<PathBuf>,
) -> Option<L1Channel> {
    if ctx.remote {
        return None;
    }
    if !ctx.chain.is_empty() {
        if let Some(target) = tmux::resolve(&ctx.chain) {
            return Some(L1Channel::Tmux(target));
        }
        let gui_exe = ctx
            .host_exe
            .as_deref()
            .filter(|exe| wezterm::is_app(&window_focus::app_name(exe)))
            .map(Path::new);
        let in_wezterm = ctx.wezterm_pane_env.is_some()
            || gui_exe.is_some()
            || ctx
                .host_app
                .as_deref()
                .is_some_and(|name| name.eq_ignore_ascii_case("wezterm"));
        if in_wezterm {
            if let Some(target) = wezterm::resolve_pane(
                gui_exe,
                ctx.wezterm_pane_env.as_deref(),
                ctx.tty.as_deref(),
                ctx.title.as_deref(),
            ) {
                return Some(L1Channel::Wezterm(target));
            }
        }
        if let Some(target) = vscode_bridge::probe(home_dir, &ctx.chain, ctx.title.as_deref()) {
            return Some(L1Channel::Vscode(target));
        }
        return None;
    }

    if ctx.running {
        return None;
    }
    if is_gui_session_with_product(provider, session_id, ctx.host_app.as_deref(), ctx.antigravity_product) {
        return None;
    }
    let cwd = ctx.cwd.as_deref().map(PathBuf::from).filter(|dir| dir.is_dir())?;
    match provider {
        "claudeCode" => {
            let cli = find_cli(home_dir, "claude")?;
            Some(L1Channel::ClaudeCli {
                cli,
                cwd,
                session_id: session_id.to_string(),
            })
        }
        "codex" => {
            let cli = find_cli(home_dir, "codex")?;
            Some(L1Channel::CodexCli {
                cli,
                cwd,
                session_id: session_id.to_string(),
            })
        }
        antigravity::PROVIDER if ctx.antigravity_product == Some(antigravity_focus::Product::Cli) => {
            let cli = find_cli(home_dir, "agy")?;
            Some(L1Channel::AgyCli {
                cli,
                cwd,
                session_id: session_id.to_string(),
            })
        }
        _ => None,
    }
}

pub fn probe_in(
    home_dir: &Path,
    app_dir: &Path,
    agent_dir: &Path,
    provider: &str,
    session_id: &str,
) -> ControlProbe {
    let ctx = resolve_context(home_dir, app_dir, agent_dir, provider, session_id);
    let can_read_history = transcript::has_transcript(home_dir, agent_dir, provider, session_id);
    let can_approve = can_approve_provider(provider);
    let l1 = resolve_l1_channel(home_dir, provider, session_id, &ctx);
    let gui = is_gui_session_with_product(provider, session_id, ctx.host_app.as_deref(), ctx.antigravity_product);
    let screen_locked = platform::session::is_locked();

    match l1 {
        Some(channel) => {
            let effort_options = channel.effort_options();
            let permission_modes = channel.permission_modes();
            let can_interrupt = interrupt::can_interrupt(provider, session_id, Some(&channel), ctx.running);
            ControlProbe {
                provider: provider.to_string(),
                session_id: session_id.to_string(),
                control_tier: "L1".to_string(),
                can_read_history,
                can_approve,
                can_send_prompt: true,
                can_switch_effort: effort_options.is_some(),
                effort_options,
                permission_modes,
                can_interrupt,
                needs_unlock: false,
                channel: Some(channel.name().to_string()),
                cwd: ctx.cwd,
                title: ctx.title,
                host_app: ctx.host_app,
                running: ctx.running,
                desktop_app: None,
                screen_locked,
                reason_code: None,
            }
        }
        None => {
            let desktop_app = terminal_session::desktop_app_from_ctx(home_dir, provider, session_id, &ctx);
            let reason_code = if desktop_app.is_some() {
                if accessibility_trusted() {
                    None
                } else {
                    Some("NO_ACCESSIBILITY".to_string())
                }
            } else {
                Some(
                    l3_reason_code(
                        provider,
                        session_id,
                        ctx.host_app.as_deref(),
                        ctx.host_exe.as_deref(),
                        !ctx.chain.is_empty(),
                        ctx.remote,
                        ctx.antigravity_product,
                    )
                    .to_string(),
                )
            };
            ControlProbe {
                provider: provider.to_string(),
                session_id: session_id.to_string(),
                control_tier: "L3".to_string(),
                can_read_history,
                can_approve,
                can_send_prompt: false,
                can_switch_effort: false,
                effort_options: None,
                permission_modes: None,
                can_interrupt: interrupt::can_interrupt(provider, session_id, None, ctx.running),
                needs_unlock: gui,
                channel: None,
                desktop_app,
                cwd: ctx.cwd,
                title: ctx.title,
                host_app: ctx.host_app,
                running: ctx.running,
                screen_locked,
                reason_code,
            }
        }
    }
}

pub(super) fn spawn_cli_command(cli: &Path, cwd: &Path, args: &[String], capture_stdout: bool, stdin_text: Option<String>) -> Result<Child, String> {
    let mut child = Command::new(cli)
        .args(args)
        .current_dir(cwd)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(if stdin_text.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(if capture_stdout { Stdio::piped() } else { Stdio::null() })
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;
    if let Some(text) = stdin_text {
        super::cli_stdin::feed(&mut child, text);
    }
    thread::sleep(SPAWN_VERIFY_WAIT);
    if let Ok(Some(status)) = child.try_wait() {
        if !status.success() {
            return Err(format!("cli exited immediately with status {status}"));
        }
    }
    Ok(child)
}

fn relay_claude_stream(provider: &str, session_id: &str, child: &mut Child) {
    if let Some(stdout) = child.stdout.take() {
        transcript::start_relay(provider, session_id, stdout);
    }
}

pub struct ControlDirs<'a> {
    pub home: &'a Path,
    pub app: &'a Path,
    pub agent: &'a Path,
}

pub fn send_l1_in(dirs: ControlDirs<'_>, provider: &str, session_id: &str, text: &str, effort: Option<&str>, model: Option<&str>, permission_mode: Option<&str>) -> ControlSendResult {
    let ctx = resolve_context(dirs.home, dirs.app, dirs.agent, provider, session_id);
    let Some(channel) = resolve_l1_channel(dirs.home, provider, session_id, &ctx) else {
        return ControlSendResult::rejected("NO_L1_CHANNEL", "no silent L1 terminal or CLI channel is available for this session");
    };
    send_l1_channel(channel, &ctx, provider, text, effort, model, permission_mode)
}

pub(super) fn send_l1_channel(channel: L1Channel, ctx: &SessionContext, provider: &str, text: &str, effort: Option<&str>, model: Option<&str>, permission_mode: Option<&str>) -> ControlSendResult {
    let mode = channel.name().to_string();
    if matches!(channel, L1Channel::Tmux(_) | L1Channel::Wezterm(_) | L1Channel::Vscode(_)) {
        if let Err(code) = super::validate_terminal_text(text) {
            return ControlSendResult::rejected(code, super::BAD_TEXT_MESSAGE);
        }
        if let Some(phase) = ctx.phase {
            if let Err(code) = super::busy_for(phase, ctx.closed, true) {
                return ControlSendResult::rejected(code, "the agent is waiting for an approval or an answer, so nothing was typed");
            }
        }
    }
    match channel {
        L1Channel::Tmux(target) => {
            if tmux::send_text(&target, text) {
                ControlSendResult::accepted_l1(mode)
            } else {
                ControlSendResult::rejected("DELIVERY_FAILED", "tmux send-keys failed")
            }
        }
        L1Channel::Wezterm(target) => {
            if wezterm::send_text(&target, text) {
                ControlSendResult::accepted_l1(mode)
            } else {
                ControlSendResult::rejected("DELIVERY_FAILED", "wezterm cli send-text failed")
            }
        }
        L1Channel::Vscode(target) => {
            match vscode_bridge::send_text(&target, &ctx.chain, ctx.title.as_deref(), text) {
                Ok(()) => ControlSendResult::accepted_l1(mode),
                Err(reason) => ControlSendResult::rejected("DELIVERY_FAILED", &reason),
            }
        }
        L1Channel::ClaudeCli { cli, cwd, session_id } => {
            match build_claude_resume_args(&session_id, text, effort, model, permission_mode) {
                Ok(args) => match spawn_cli_command(&cli, &cwd, &args, true, Some(sanitize_prompt_text(text))) {
                    Ok(mut child) => {
                        relay_claude_stream(provider, &session_id, &mut child);
                        interrupt::track(provider, &session_id, child);
                        ControlSendResult::accepted_l1(mode)
                    }
                    Err(reason) => ControlSendResult::rejected("DELIVERY_FAILED", &reason),
                },
                Err(code) => ControlSendResult::rejected(code, "invalid claude CLI resume parameters"),
            }
        }
        L1Channel::CodexCli { cli, cwd, session_id } => {
            match build_codex_resume_args(&session_id, text, effort, model) {
                Ok(args) => match spawn_cli_command(&cli, &cwd, &args, false, Some(sanitize_prompt_text(text))) {
                    Ok(child) => {
                        interrupt::track(provider, &session_id, child);
                        ControlSendResult::accepted_l1(mode)
                    }
                    Err(reason) => ControlSendResult::rejected("DELIVERY_FAILED", &reason),
                },
                Err(code) => ControlSendResult::rejected(code, "invalid codex CLI resume parameters"),
            }
        }
        L1Channel::AgyCli { cli, cwd, session_id } => {
            match build_agy_resume_args(&session_id, text, effort, model, permission_mode) {
                Ok(args) => match spawn_cli_command(&cli, &cwd, &args, false, None) {
                    Ok(child) => {
                        interrupt::track(provider, &session_id, child);
                        ControlSendResult::accepted_l1(mode)
                    }
                    Err(reason) => ControlSendResult::rejected("DELIVERY_FAILED", &reason),
                },
                Err(code) => ControlSendResult::rejected(code, "invalid agy CLI resume parameters"),
            }
        }
    }
}

use std::{
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::{
    agent_status::{
        command_flags::{CommandExt, CREATE_NO_WINDOW},
        session_records, transcript,
    },
    plugin_kernel::mobile_new_session_grants::{strip_verbatim_prefix, NewSessionPermissionCap},
};

use super::{cli_stdin, interrupt, l1::ControlDirs};

pub(super) const CLAUDE_EFFORTS: &[&str] = &["low", "medium", "high", "max"];
const WAIT_TIMEOUT: Duration = Duration::from_secs(10);
const WAIT_POLL: Duration = Duration::from_millis(150);
const MAX_CLIENT_ID_CHARS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnOutcome {
    Ready,
    Pending,
}

pub fn find_strict_cli_binary(home_dir: &Path, name: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH");
    find_strict_cli_binary_in_paths(path_var.as_deref(), home_dir, name)
}

pub fn find_strict_cli_binary_in_paths(path_var: Option<&OsStr>, home_dir: &Path, name: &str) -> Option<PathBuf> {
    let candidates: Vec<&str> = if cfg!(windows) {
        match name {
            "claude" => vec!["claude.exe"],
            _ => return None,
        }
    } else {
        match name {
            "claude" => vec!["claude"],
            _ => return None,
        }
    };
    let mut dirs: Vec<PathBuf> = path_var
        .into_iter()
        .flat_map(env::split_paths)
        .filter(|dir| !dir.as_os_str().is_empty() && dir.is_absolute())
        .collect();
    if cfg!(not(windows)) {
        let local_bin = home_dir.join(".local").join("bin");
        if local_bin.is_absolute() {
            dirs.push(local_bin);
        }
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
    }
    for dir in dirs {
        for candidate in &candidates {
            let path = dir.join(candidate);
            if !is_executable_file(&path) {
                continue;
            }
            let Ok(canonical) = fs::canonicalize(&path) else {
                continue;
            };
            let Some(cleaned) = strip_verbatim_prefix(&canonical) else {
                continue;
            };
            if cleaned.is_absolute() && is_executable_file(&cleaned) {
                return Some(cleaned);
            }
        }
    }
    None
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && (meta.permissions().mode() & 0o111) != 0)
}

#[cfg(not(unix))]
fn is_executable_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
}

pub fn is_valid_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 8 | 13 | 18 | 23) {
            if *byte != b'-' {
                return false;
            }
        } else if !byte.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

pub fn is_valid_client_id(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && trimmed.len() <= MAX_CLIENT_ID_CHARS
        && !trimmed.chars().any(|ch| ch.is_control())
}

pub fn build_claude_new_session_args(
    session_id: &str,
    permission_mode: &str,
    effort: Option<&str>,
    cap: NewSessionPermissionCap,
) -> Result<Vec<String>, &'static str> {
    if !is_valid_uuid(session_id) {
        return Err("BAD_PARAMS");
    }
    if !cap.allows(permission_mode) {
        return Err("PERMISSION_MODE_NOT_ALLOWED");
    }
    let mut args = vec![
        "-p".to_owned(),
        "--session-id".to_owned(),
        session_id.to_owned(),
        "--output-format".to_owned(),
        "stream-json".to_owned(),
        "--verbose".to_owned(),
        "--include-partial-messages".to_owned(),
        "--permission-mode".to_owned(),
        permission_mode.to_owned(),
    ];
    if let Some(raw_effort) = effort.map(str::trim).filter(|value| !value.is_empty()) {
        let lower = raw_effort.to_ascii_lowercase();
        if !CLAUDE_EFFORTS.contains(&lower.as_str()) {
            return Err("BAD_PARAMS");
        }
        args.push("--effort".to_owned());
        args.push(lower);
    }
    Ok(args)
}

fn session_visible(dirs: ControlDirs<'_>, provider: &str, session_id: &str) -> bool {
    transcript::has_transcript(dirs.home, dirs.agent, provider, session_id)
        || session_records::read(dirs.app, session_id).is_some()
}

#[expect(clippy::too_many_arguments, reason = "internal spawn helper mirrors launch fields")]
pub(super) fn spawn_and_wait_claude(
    dirs: ControlDirs<'_>,
    cli: &Path,
    cwd: &Path,
    args: &[String],
    provider: &str,
    session_id: &str,
    device_id: &str,
    stdin_text: String,
) -> Result<SpawnOutcome, String> {
    let mut cmd = Command::new(cli);
    cmd.args(args)
        .current_dir(cwd)
        .creation_flags(CREATE_NO_WINDOW)
        .env("FUYU_STARTED_BY", "mobile")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);

    let mut child = cmd.spawn().map_err(|error| format!("Could not start Claude Code: {error}"))?;
    cli_stdin::feed(&mut child, stdin_text);
    if let Some(stdout) = child.stdout.take() {
        transcript::start_relay(provider, session_id, stdout);
    }

    let deadline = Instant::now() + WAIT_TIMEOUT;
    loop {
        if session_visible(dirs, provider, session_id) {
            if matches!(child.try_wait(), Ok(None)) {
                interrupt::track_mobile_new_session(provider, session_id, device_id, child);
            }
            return Ok(SpawnOutcome::Ready);
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return Err(format!("Claude Code exited immediately with status {status}"));
                }
                return Ok(if session_visible(dirs, provider, session_id) {
                    SpawnOutcome::Ready
                } else {
                    SpawnOutcome::Pending
                });
            }
            Ok(None) => {}
            Err(error) => return Err(format!("Could not inspect Claude Code process: {error}")),
        }
        if Instant::now() >= deadline {
            interrupt::track_mobile_new_session(provider, session_id, device_id, child);
            return Ok(SpawnOutcome::Pending);
        }
        thread::sleep(WAIT_POLL);
    }
}

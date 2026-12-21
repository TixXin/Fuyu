use std::{
    ffi::c_void,
    io::Read,
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

const OSASCRIPT_TIMEOUT: Duration = Duration::from_secs(5);
const OSASCRIPT_POLL: Duration = Duration::from_millis(20);
const MAX_STDIO_BYTES: u64 = 16 * 1024;

const TYPE_APPLICATION_BUNDLE_ID: u32 = u32::from_be_bytes(*b"bund");
const TYPE_WILD_CARD: u32 = u32::from_be_bytes(*b"****");
const PARAM_ERR: i32 = -50;

#[repr(C, packed(2))]
struct AeDesc {
    descriptor_type: u32,
    data_handle: *mut c_void,
}

struct OwnedAeDesc(AeDesc);

impl Drop for OwnedAeDesc {
    fn drop(&mut self) {
        unsafe {
            let _ = AEDisposeDesc(&mut self.0);
        }
    }
}

#[link(name = "CoreServices", kind = "framework")]
extern "C" {
    fn AECreateDesc(type_code: u32, data_ptr: *const c_void, data_size: isize, result: *mut AeDesc) -> i16;
    fn AEDisposeDesc(desc: *mut AeDesc) -> i16;
    fn AEDeterminePermissionToAutomateTarget(
        target: *const AeDesc,
        event_class: u32,
        event_id: u32,
        ask_user_if_needed: u8,
    ) -> i32;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabScriptError {
    NotAuthorized,
    TimedOut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CommandOutcome {
    Exited {
        success: bool,
        stdout: String,
        stderr: String,
    },
    TimedOut,
    SpawnFailed,
}

const TERMINAL: &str = r#"tell application "Terminal"
  repeat with w in windows
    repeat with t in tabs of w
      if tty of t is "TTY" then
        set selected of t to true
        set index of w to 1
        return "ok"
      end if
    end repeat
  end repeat
end tell"#;

const ITERM: &str = r#"tell application "iTerm2"
  repeat with w in windows
    repeat with t in tabs of w
      repeat with s in sessions of t
        if tty of s is "TTY" then
          select w
          select t
          select s
          return "ok"
        end if
      end repeat
    end repeat
  end repeat
end tell"#;

const GHOSTTY: &str = r#"tell application "Ghostty"
  repeat with w in windows
    repeat with t in tabs of w
      repeat with s in terminals of t
        if tty of s is "TTY" then
          activate window w
          select tab t
          focus s
          return "ok"
        end if
      end repeat
    end repeat
  end repeat
end tell"#;

const TERMINAL_SELECTED_TTY: &str = r#"tell application "Terminal"
  if (count of windows) is 0 then return ""
  return tty of selected tab of front window
end tell"#;

const ITERM_SELECTED_TTY: &str = r#"tell application "iTerm2"
  if (count of windows) is 0 then return ""
  return tty of current session of current window
end tell"#;

const GHOSTTY_SELECTED_TTY: &str = r#"tell application "Ghostty"
  if (count of windows) is 0 then return ""
  return tty of focused terminal of selected tab of front window
end tell"#;

pub fn is_tty_path(tty: &str) -> bool {
    tty.strip_prefix("/dev/tty").is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric()))
}

pub fn script_for(app: &str) -> Option<&'static str> {
    match app {
        "terminal" => Some(TERMINAL),
        "iterm" | "iterm2" => Some(ITERM),
        "ghostty" => Some(GHOSTTY),
        _ => None,
    }
}

pub fn selected_tty_script_for(app: &str) -> Option<&'static str> {
    match app {
        "terminal" => Some(TERMINAL_SELECTED_TTY),
        "iterm" | "iterm2" => Some(ITERM_SELECTED_TTY),
        "ghostty" => Some(GHOSTTY_SELECTED_TTY),
        _ => None,
    }
}

pub fn bundle_id_for(app: &str) -> Option<&'static str> {
    match app {
        "terminal" => Some("com.apple.Terminal"),
        "iterm" | "iterm2" => Some("com.googlecode.iterm2"),
        "ghostty" => Some("com.mitchellh.ghostty"),
        _ => None,
    }
}

pub fn supports(app: &str) -> bool {
    script_for(app).is_some()
}

fn automation_status_for_bundle_id(bundle_id: &str) -> i32 {
    let bytes = bundle_id.as_bytes();
    let Ok(len) = isize::try_from(bytes.len()) else {
        return PARAM_ERR;
    };
    let mut desc = AeDesc {
        descriptor_type: 0,
        data_handle: std::ptr::null_mut(),
    };
    let created = unsafe { AECreateDesc(TYPE_APPLICATION_BUNDLE_ID, bytes.as_ptr().cast(), len, &mut desc) };
    if created != 0 {
        return i32::from(created);
    }
    let owned = OwnedAeDesc(desc);
    unsafe { AEDeterminePermissionToAutomateTarget(&owned.0, TYPE_WILD_CARD, TYPE_WILD_CARD, 0) }
}

pub fn automation_status(app: &str, pid: Option<i32>) -> Option<i32> {
    let bundle = pid
        .and_then(super::apps::bundle_id)
        .or_else(|| bundle_id_for(app).map(str::to_string))?;
    Some(automation_status_for_bundle_id(&bundle))
}

fn parse_tty_output(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    is_tty_path(trimmed).then(|| trimmed.to_string())
}

fn read_bounded(stream: Option<impl Read>) -> String {
    let Some(stream) = stream else {
        return String::new();
    };
    let mut bytes = Vec::new();
    let _ = stream.take(MAX_STDIO_BYTES).read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

fn wait_with_timeout(child: &mut Child, timeout: Duration, poll: Duration) -> Option<ExitStatus> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) => {
                let elapsed = started.elapsed();
                if elapsed >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                thread::sleep(poll.min(timeout.saturating_sub(elapsed)));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn run_command_with_timeout(mut command: Command, timeout: Duration) -> CommandOutcome {
    let Ok(mut child) = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    else {
        return CommandOutcome::SpawnFailed;
    };
    let Some(status) = wait_with_timeout(&mut child, timeout, OSASCRIPT_POLL) else {
        return CommandOutcome::TimedOut;
    };
    let stdout = read_bounded(child.stdout.take());
    let stderr = read_bounded(child.stderr.take());
    CommandOutcome::Exited {
        success: status.success(),
        stdout,
        stderr,
    }
}

fn is_not_authorized_stderr(stderr: &str) -> bool {
    stderr.contains("(-1743)") || stderr.contains("(-1744)")
}

fn classify_command_outcome(outcome: CommandOutcome) -> Result<Option<String>, TabScriptError> {
    match outcome {
        CommandOutcome::Exited {
            success: true,
            stdout,
            ..
        } => Ok(Some(stdout)),
        CommandOutcome::Exited {
            success: false,
            stderr,
            ..
        } => {
            if is_not_authorized_stderr(&stderr) {
                Err(TabScriptError::NotAuthorized)
            } else {
                Ok(None)
            }
        }
        CommandOutcome::TimedOut => Err(TabScriptError::TimedOut),
        CommandOutcome::SpawnFailed => Ok(None),
    }
}

fn run_osascript(script: &str, timeout: Duration) -> Result<Option<String>, TabScriptError> {
    let mut cmd = Command::new("/usr/bin/osascript");
    cmd.arg("-e").arg(script);
    classify_command_outcome(run_command_with_timeout(cmd, timeout))
}

pub fn selected_tty_checked(app: &str) -> Result<Option<String>, TabScriptError> {
    let Some(script) = selected_tty_script_for(app) else {
        return Ok(None);
    };
    let stdout = run_osascript(script, OSASCRIPT_TIMEOUT)?;
    Ok(stdout.as_deref().and_then(parse_tty_output))
}

pub fn select_checked(app: &str, tty: &str) -> Result<bool, TabScriptError> {
    if !is_tty_path(tty) {
        return Ok(false);
    }
    let Some(script) = script_for(app) else {
        return Ok(false);
    };
    let stdout = run_osascript(&script.replace("TTY", tty), OSASCRIPT_TIMEOUT)?;
    Ok(stdout.is_some_and(|raw| raw.trim() == "ok"))
}

pub fn selected_tty(app: &str) -> Option<String> {
    selected_tty_checked(app).ok().flatten()
}

pub fn select(app: &str, tty: &str) -> bool {
    select_checked(app, tty).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use std::{
        mem::{align_of, offset_of, size_of},
        process::Command,
        time::{Duration, Instant},
    };

    use super::{
        automation_status_for_bundle_id, bundle_id_for, classify_command_outcome, is_tty_path, parse_tty_output,
        run_command_with_timeout, script_for, selected_tty, selected_tty_script_for, supports, AeDesc, CommandOutcome,
        TabScriptError,
    };

    #[test]
    fn only_real_tty_paths_reach_the_script() {
        assert!(is_tty_path("/dev/ttys003"));
        assert!(!is_tty_path("/dev/ttys003\" & do shell script \"x"));
        assert!(!is_tty_path("/dev/tty"));
        assert!(!is_tty_path("ttys003"));
    }

    #[test]
    fn supports_terminal_iterm_and_ghostty() {
        for app in ["terminal", "iterm", "iterm2", "ghostty"] {
            assert!(supports(app));
        }
        assert!(!supports("alacritty"));
        let ghostty = script_for("ghostty").unwrap();
        assert!(ghostty.contains("select tab t") && ghostty.contains("focus s"));
    }

    #[test]
    fn bundle_id_for_covers_supported_terminals() {
        assert_eq!(bundle_id_for("terminal"), Some("com.apple.Terminal"));
        assert_eq!(bundle_id_for("iterm"), Some("com.googlecode.iterm2"));
        assert_eq!(bundle_id_for("iterm2"), Some("com.googlecode.iterm2"));
        assert_eq!(bundle_id_for("ghostty"), Some("com.mitchellh.ghostty"));
        assert_eq!(bundle_id_for("alacritty"), None);
    }

    #[test]
    fn ae_desc_matches_macos_packed_layout() {
        assert_eq!(size_of::<AeDesc>(), 12);
        assert_eq!(align_of::<AeDesc>(), 2);
        assert_eq!(offset_of!(AeDesc, descriptor_type), 0);
        assert_eq!(offset_of!(AeDesc, data_handle), 4);
    }

    #[test]
    fn automation_status_reports_not_running_for_absent_bundle_without_prompting() {
        assert_eq!(automation_status_for_bundle_id("com.example.fuyu-not-running-test"), -600);
    }

    #[test]
    fn command_runner_reads_output_and_kills_timed_out_child() {
        let mut echo = Command::new("/bin/echo");
        echo.arg("ok");
        assert_eq!(
            classify_command_outcome(run_command_with_timeout(echo, Duration::from_secs(2))),
            Ok(Some("ok\n".to_string()))
        );

        let mut sleeper = Command::new("/bin/sleep");
        sleeper.arg("5");
        let started = Instant::now();
        let outcome = classify_command_outcome(run_command_with_timeout(sleeper, Duration::from_millis(80)));
        assert_eq!(outcome, Err(TabScriptError::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn stderr_classifier_distinguishes_automation_denial_from_other_errors() {
        let denied = CommandOutcome::Exited {
            success: false,
            stdout: String::new(),
            stderr: "execution error: Not authorized to send Apple events to Terminal. (-1743)".to_string(),
        };
        assert_eq!(classify_command_outcome(denied), Err(TabScriptError::NotAuthorized));

        let consent = CommandOutcome::Exited {
            success: false,
            stdout: String::new(),
            stderr: "execution error: User consent required (-1744)".to_string(),
        };
        assert_eq!(classify_command_outcome(consent), Err(TabScriptError::NotAuthorized));

        let other = CommandOutcome::Exited {
            success: false,
            stdout: String::new(),
            stderr: "execution error: Can't get window 1. (-1728)".to_string(),
        };
        assert_eq!(classify_command_outcome(other), Ok(None));
        assert_eq!(classify_command_outcome(CommandOutcome::TimedOut), Err(TabScriptError::TimedOut));
        assert_eq!(classify_command_outcome(CommandOutcome::SpawnFailed), Ok(None));
    }

    #[test]
    fn selected_tty_scripts_and_output_validation_cover_each_terminal() {
        assert!(selected_tty_script_for("terminal").unwrap().contains("tty of selected tab of front window"));
        assert!(selected_tty_script_for("iterm").unwrap().contains("tty of current session of current window"));
        assert!(selected_tty_script_for("iterm2").unwrap().contains("tty of current session of current window"));
        assert!(selected_tty_script_for("ghostty").unwrap().contains("tty of focused terminal of selected tab of front window"));
        assert_eq!(selected_tty_script_for("alacritty"), None);
        assert_eq!(selected_tty_script_for(""), None);
        assert_eq!(selected_tty("alacritty"), None);

        assert_eq!(parse_tty_output(" /dev/ttys012\n").as_deref(), Some("/dev/ttys012"));
        assert_eq!(parse_tty_output(""), None);
        assert_eq!(parse_tty_output("/dev/tty"), None);
        assert_eq!(parse_tty_output("/dev/ttys012; rm -rf /"), None);
        assert_eq!(parse_tty_output("missing value"), None);
    }
}

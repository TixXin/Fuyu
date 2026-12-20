use std::process::Command;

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

pub fn supports(app: &str) -> bool {
    script_for(app).is_some()
}

fn parse_tty_output(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    is_tty_path(trimmed).then(|| trimmed.to_string())
}

pub fn selected_tty(app: &str) -> Option<String> {
    let script = selected_tty_script_for(app)?;
    let output = Command::new("/usr/bin/osascript").arg("-e").arg(script).output().ok()?;
    output
        .status
        .success()
        .then(|| parse_tty_output(&String::from_utf8_lossy(&output.stdout)))
        .flatten()
}

pub fn select(app: &str, tty: &str) -> bool {
    if !is_tty_path(tty) {
        return false;
    }
    let Some(script) = script_for(app) else {
        return false;
    };
    Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script.replace("TTY", tty))
        .output()
        .is_ok_and(|output| output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "ok")
}

#[cfg(test)]
mod tests {
    use super::{is_tty_path, parse_tty_output, script_for, selected_tty, selected_tty_script_for, supports};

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

use super::command_flags::{CommandExt, CREATE_NO_WINDOW};
use std::env;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;

use super::title::only_tab_titled;
use fuyu_platform::platform;

#[cfg(windows)]
const GUI_EXE: &str = "wezterm-gui.exe";
#[cfg(not(windows))]
const GUI_EXE: &str = "wezterm-gui";
#[cfg(windows)]
const CLI_EXE: &str = "wezterm.exe";
#[cfg(not(windows))]
const CLI_EXE: &str = "wezterm";

pub fn is_app(app: &str) -> bool {
    matches!(app, "wezterm" | "wezterm-gui")
}

pub fn prefer_apps() -> Vec<String> {
    if cfg!(target_os = "macos") {
        vec!["wezterm".to_string(), "wezterm-gui".to_string()]
    } else {
        vec!["wezterm-gui".to_string(), "wezterm".to_string()]
    }
}

#[derive(Debug, Deserialize)]
struct Pane {
    pane_id: u64,
    title: String,
    #[serde(default)]
    tty_name: Option<String>,
}

fn cli_beside(gui_exe: Option<&Path>) -> Option<PathBuf> {
    let gui = match gui_exe {
        Some(path) => path.to_path_buf(),
        None => PathBuf::from(platform::process::running_executable(&[GUI_EXE])?),
    };
    let cli = gui.with_file_name(CLI_EXE);
    cli.is_file().then_some(cli)
}

fn run(cli: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let output = Command::new(cli).args(args).creation_flags(CREATE_NO_WINDOW).output().ok()?;
    output.status.success().then_some(output.stdout)
}

fn select_pane_id(list: &[u8], tty: Option<&str>, title: Option<&str>) -> Option<u64> {
    let panes: Vec<Pane> = serde_json::from_slice(list).ok()?;
    if let Some(tty) = tty.filter(|tty| !tty.is_empty()) {
        if let Some(pane) = panes.iter().find(|pane| pane.tty_name.as_deref() == Some(tty)) {
            return Some(pane.pane_id);
        }
    }
    let title = title.filter(|title| !title.is_empty())?;
    let titles: Vec<String> = panes.iter().map(|pane| pane.title.clone()).collect();
    only_tab_titled(&titles, title).map(|index| panes[index].pane_id)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeztermTarget {
    cli: PathBuf,
    pub pane_id: u64,
}

pub fn parse_pane_id_env(value: &str) -> Option<u64> {
    let trimmed = value.trim();
    (!trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_digit()))
        .then(|| trimmed.parse::<u64>().ok())
        .flatten()
}

fn find_cli_on_path() -> Option<PathBuf> {
    env::var_os("PATH")
        .into_iter()
        .flat_map(|value| env::split_paths(&value).collect::<Vec<_>>())
        .map(|dir| dir.join(CLI_EXE))
        .find(|path| path.is_file())
}

fn cli_for(gui_exe: Option<&Path>) -> Option<PathBuf> {
    cli_beside(gui_exe).or_else(find_cli_on_path)
}

fn run_with_stdin(cli: &Path, args: &[&str], bytes: &[u8]) -> bool {
    let Ok(mut child) = Command::new(cli)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        if stdin.write_all(bytes).is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return false;
        }
    }
    child.wait().is_ok_and(|status| status.success())
}

pub fn select_pane_id_with_env(list: &[u8], pane_id_env: Option<&str>, tty: Option<&str>, title: Option<&str>) -> Option<u64> {
    let panes: Vec<Pane> = serde_json::from_slice(list).ok()?;
    if let Some(wanted) = pane_id_env.and_then(parse_pane_id_env) {
        if panes.iter().any(|pane| pane.pane_id == wanted) {
            return Some(wanted);
        }
    }
    if let Some(tty) = tty.filter(|tty| !tty.is_empty()) {
        if let Some(pane) = panes.iter().find(|pane| pane.tty_name.as_deref() == Some(tty)) {
            return Some(pane.pane_id);
        }
    }
    let title = title.filter(|title| !title.is_empty())?;
    let titles: Vec<String> = panes.iter().map(|pane| pane.title.clone()).collect();
    only_tab_titled(&titles, title).map(|index| panes[index].pane_id)
}

pub fn resolve_pane(
    gui_exe: Option<&Path>,
    pane_id_env: Option<&str>,
    tty: Option<&str>,
    title: Option<&str>,
) -> Option<WeztermTarget> {
    if pane_id_env.is_none_or(str::is_empty) && tty.is_none_or(str::is_empty) && title.is_none_or(str::is_empty) {
        return None;
    }
    let cli = cli_for(gui_exe)?;
    let list = run(&cli, &["cli", "list", "--format", "json"])?;
    let pane_id = select_pane_id_with_env(&list, pane_id_env, tty, title)?;
    Some(WeztermTarget { cli, pane_id })
}

pub fn send_text(target: &WeztermTarget, text: &str) -> bool {
    if super::control::validate_terminal_text(text).is_err() {
        return false;
    }
    let trimmed = text.trim_end_matches('\n');
    if trimmed.trim().is_empty() {
        return false;
    }
    let id = target.pane_id.to_string();
    run_with_stdin(&target.cli, &["cli", "send-text", "--pane-id", &id], trimmed.as_bytes())
        && run_with_stdin(&target.cli, &["cli", "send-text", "--pane-id", &id, "--no-paste"], b"\r")
}

pub fn send_escape(target: &WeztermTarget) -> bool {
    let id = target.pane_id.to_string();
    run_with_stdin(&target.cli, &["cli", "send-text", "--pane-id", &id, "--no-paste"], b"\x1b")
}

pub fn activate_pane(gui_exe: Option<&Path>, tty: Option<&str>, title: Option<&str>) -> bool {
    if tty.is_none_or(str::is_empty) && title.is_none_or(str::is_empty) {
        return false;
    }
    let Some(cli) = cli_beside(gui_exe) else {
        return false;
    };
    let Some(pane) = run(&cli, &["cli", "list", "--format", "json"])
        .and_then(|list| select_pane_id(&list, tty, title))
    else {
        return false;
    };
    run(&cli, &["cli", "activate-pane", "--pane-id", &pane.to_string()]).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pane_is_found_by_tty_first_then_by_the_title_claude_code_set() {
        let list = br#"[
            {"window_id":0,"tab_id":0,"pane_id":0,"title":"\u25d1 Fuyu \u4e0a\u6e38\u4ed3\u5e93","cwd":"file:///F:/x","tty_name":"/dev/ttys002"},
            {"window_id":0,"tab_id":1,"pane_id":4,"title":"\u2733 T7 shield sync","cwd":"file:///F:/y","tty_name":"/dev/ttys007"},
            {"window_id":0,"tab_id":2,"pane_id":5,"title":"scg6928@ln2: ~","cwd":""}
        ]"#;
        assert_eq!(select_pane_id(list, None, Some("Fuyu 上游仓库")), Some(0));
        assert_eq!(select_pane_id(list, None, Some("T7 shield sync")), Some(4));
        assert_eq!(select_pane_id(list, Some("/dev/ttys007"), None), Some(4));
        assert_eq!(select_pane_id(list, None, Some("something else")), None);
        assert_eq!(select_pane_id(b"not json", None, Some("T7 shield sync")), None);
        assert!(is_app("wezterm") && is_app("wezterm-gui") && !is_app("ghostty"));
    }

    #[test]
    fn send_text_rejects_control_characters_and_allows_multiline_cjk_and_emoji() {
        let dir = env::temp_dir().join(format!("fuyu-wezterm-ctrl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("called.txt");
        let cli = if cfg!(windows) {
            let script = dir.join("fake-wezterm.cmd");
            std::fs::write(&script, format!("@echo off\r\necho called>>\"{}\"\r\nexit /b 0\r\n", marker.display())).unwrap();
            script
        } else {
            let script = dir.join("fake-wezterm.sh");
            std::fs::write(&script, format!("#!/bin/sh\necho called >> \"{}\"\nexit 0\n", marker.display())).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            script
        };
        let target = WeztermTarget { cli, pane_id: 7 };
        for bad in [
            "stop\x03",
            "hello\x1b[201~rm -rf /",
            "hello\x1b[31mred",
            "csi\u{009b}201~cmd",
            "hello\rworld",
            "eof\x04",
            "nul\0byte",
            "del\x7f",
            "   \n\t ",
        ] {
            assert!(!send_text(&target, bad), "expected rejection for {bad:?}");
        }
        assert!(!marker.exists(), "wezterm cli must not run for rejected text");
        assert!(send_text(&target, "第一行：跑单测\n第二行：\t看结果 🎉🚀👨‍👩‍👧‍👦"));
        assert!(marker.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

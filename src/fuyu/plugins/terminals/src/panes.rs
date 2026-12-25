use std::collections::BTreeMap;

use fuyu_plugin::api::Caller;
use fuyu_system_machine::process::{Process, Run, Which};
use serde::Deserialize;

use crate::matching::only_tab_titled;

const TIMEOUT_MS: u64 = 5_000;
const OSASCRIPT: &str = "/usr/bin/osascript";

pub async fn output(process: &dyn Process, program: &str, args: &[&str]) -> Option<String> {
    let request = Run {
        program: program.to_string(),
        args: args.iter().map(|arg| (*arg).to_string()).collect(),
        timeout_ms: Some(TIMEOUT_MS),
        ..Run::default()
    };
    let done = process.run(Caller::default(), request).await.ok()?;
    (done.code == Some(0)).then_some(done.stdout)
}

#[derive(Debug, Deserialize)]
struct WeztermPane {
    pane_id: u64,
    title: String,
    #[serde(default)]
    tty_name: Option<String>,
}

pub fn wezterm_pane(list: &str, pane: Option<&str>, tty: Option<&str>, title: &str) -> Option<u64> {
    let panes: Vec<WeztermPane> = serde_json::from_str(list).ok()?;
    let wanted = pane.map(str::trim).filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()));
    if let Some(id) = wanted.and_then(|id| id.parse::<u64>().ok())
        && panes.iter().any(|one| one.pane_id == id)
    {
        return Some(id);
    }
    if let Some(tty) = tty.filter(|tty| !tty.is_empty())
        && let Some(found) = panes.iter().find(|one| one.tty_name.as_deref() == Some(tty))
    {
        return Some(found.pane_id);
    }
    only_tab_titled(panes.iter().map(|one| one.title.as_str()), title).map(|at| panes[at].pane_id)
}

fn is_bundle(path: &str, system: &str) -> bool {
    system == "macos" && path.trim_end_matches('/').ends_with(".app")
}

pub fn wezterm_cli(gui: Option<&str>, system: &str) -> Option<String> {
    let path = gui.filter(|path| !path.is_empty())?.replace('\\', "/");
    if is_bundle(&path, system) {
        return Some(format!("{}/Contents/MacOS/wezterm", path.trim_end_matches('/')));
    }
    let (folder, _) = path.rsplit_once('/')?;
    let file = if system == "macos" { "wezterm" } else { "wezterm.exe" };
    Some(format!("{folder}/{file}"))
}

async fn listed(process: &dyn Process, cli: String) -> Option<(String, String)> {
    let list = output(process, &cli, &["cli", "list", "--format", "json"]).await?;
    Some((cli, list))
}

pub async fn wezterm_activate(
    process: &dyn Process,
    gui: Option<&str>,
    system: &str,
    env: &BTreeMap<String, String>,
    tty: Option<&str>,
    title: &str,
) -> bool {
    let beside = wezterm_cli(gui, system);
    let may_look = beside.is_none() || gui.is_some_and(|gui| is_bundle(gui, system));
    let mut asked = match beside {
        Some(cli) => listed(process, cli).await,
        None => None,
    };
    if asked.is_none() && may_look {
        let on_path = process.which(Caller::default(), Which { name: "wezterm".to_string() }).await;
        if let Some(cli) = on_path.ok().flatten() {
            asked = listed(process, cli).await;
        }
    }
    let Some((cli, list)) = asked else { return false };
    let Some(pane) = wezterm_pane(&list, env.get("WEZTERM_PANE").map(String::as_str), tty, title) else {
        return false;
    };
    output(process, &cli, &["cli", "activate-pane", "--pane-id", &pane.to_string()]).await.is_some()
}

const TERMINAL_APP: &str = r#"tell application "Terminal"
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

pub fn is_tty_path(tty: &str) -> bool {
    tty.strip_prefix("/dev/tty").is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric()))
}

pub fn mac_script(app: &str, tty: &str) -> Option<String> {
    let script = match app {
        "terminal" => TERMINAL_APP,
        "iterm" | "iterm2" => ITERM,
        "ghostty" => GHOSTTY,
        _ => return None,
    };
    is_tty_path(tty).then(|| script.replace("TTY", tty))
}

pub async fn mac_tab(process: &dyn Process, app: &str, tty: &str) -> Option<bool> {
    let script = mac_script(app, tty)?;
    let said = output(process, OSASCRIPT, &["-e", &script]).await;
    Some(said.is_some_and(|said| said.trim() == "ok"))
}

use std::collections::BTreeMap;

use fuyu_plugin::api::Caller;
use fuyu_system_machine::process::{Pid, Process, Run, Which};
use serde::Deserialize;

use crate::host;
use crate::matching::only_tab_titled;

const TIMEOUT_MS: u64 = 5_000;
const OSASCRIPT: &str = "/usr/bin/osascript";
const TMUX_FALLBACKS: [&str; 3] = ["/opt/homebrew/bin/tmux", "/usr/local/bin/tmux", "/usr/bin/tmux"];
const PANE_FORMAT: &str = "#{pane_tty}\t#{session_name}\t#{window_id}\t#{pane_id}\t#{pane_pid}";
const CLIENT_FORMAT: &str = "#{client_session}\t#{client_pid}\t#{client_tty}";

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

pub fn wezterm_cli(gui: Option<&str>, system: &str) -> Option<String> {
    let path = gui.filter(|path| !path.is_empty())?.replace('\\', "/");
    let (folder, _) = path.rsplit_once('/')?;
    let file = if system == "macos" { "wezterm" } else { "wezterm.exe" };
    Some(format!("{folder}/{file}"))
}

pub async fn wezterm_activate(
    process: &dyn Process,
    gui: Option<&str>,
    system: &str,
    env: &BTreeMap<String, String>,
    tty: Option<&str>,
    title: &str,
) -> bool {
    let cli = match wezterm_cli(gui, system) {
        Some(cli) => cli,
        None => {
            let found = process.which(Caller::default(), Which { name: "wezterm".to_string() }).await;
            let Some(cli) = found.ok().flatten() else { return false };
            cli
        }
    };
    let Some(list) = output(process, &cli, &["cli", "list", "--format", "json"]).await else { return false };
    let Some(pane) = wezterm_pane(&list, env.get("WEZTERM_PANE").map(String::as_str), tty, title) else {
        return false;
    };
    output(process, &cli, &["cli", "activate-pane", "--pane-id", &pane.to_string()]).await.is_some()
}

pub fn socket_from_env(value: &str) -> Option<&str> {
    let socket = value.split(',').next()?.trim();
    (socket.len() > 1 && socket.starts_with('/')).then_some(socket)
}

fn is_id(id: &str, sigil: char) -> bool {
    id.strip_prefix(sigil).is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pane {
    pub session: String,
    pub window: String,
    pub pane: String,
}

pub fn find_pane(list: &str, tty: Option<&str>, pids: &[u32]) -> Option<Pane> {
    list.lines().find_map(|line| {
        let mut parts = line.split('\t');
        let (pane_tty, session, window, pane, pid) =
            (parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        if session.is_empty() || !is_id(window, '@') || !is_id(pane, '%') {
            return None;
        }
        let on_tty = tty.is_some_and(|wanted| !pane_tty.is_empty() && pane_tty == wanted);
        let on_pid = pid.trim().parse::<u32>().is_ok_and(|pid| pids.contains(&pid));
        (on_tty || on_pid)
            .then(|| Pane { session: session.to_string(), window: window.to_string(), pane: pane.to_string() })
    })
}

pub fn find_client(list: &str, session: &str) -> Option<(u32, Option<String>)> {
    list.lines().find_map(|line| {
        let mut parts = line.split('\t');
        let (of, pid, tty) = (parts.next()?, parts.next()?, parts.next()?);
        let pid = pid.trim().parse::<u32>().ok().filter(|pid| *pid != 0 && of == session)?;
        Some((pid, Some(tty.trim().to_string()).filter(|tty| !tty.is_empty())))
    })
}

#[derive(Debug, Clone)]
pub struct Tmux {
    cli: String,
    socket: Option<String>,
    target: Pane,
    pub client_tty: Option<String>,
}

fn with_socket<'a>(socket: Option<&'a str>, args: &[&'a str]) -> Vec<&'a str> {
    let mut all: Vec<&str> = socket.map(|socket| vec!["-S", socket]).unwrap_or_default();
    all.extend_from_slice(args);
    all
}

async fn client_chain(process: &dyn Process, pid: u32, pids: &mut Vec<u32>) {
    let Ok(client) = process.info(Caller::default(), Pid { pid }).await else { return };
    let mut chain = vec![client.pid];
    host::extend(process, &client, &mut chain, &mut Vec::new()).await;
    for pid in chain {
        if !pids.contains(&pid) {
            pids.push(pid);
        }
    }
}

pub async fn tmux(
    process: &dyn Process,
    env: &BTreeMap<String, String>,
    names: &[String],
    tty: Option<&str>,
    pids: &mut Vec<u32>,
) -> Option<Tmux> {
    let socket = env.get("TMUX").and_then(|value| socket_from_env(value)).map(str::to_string);
    if socket.is_none() && !names.iter().any(|name| name == "tmux") {
        return None;
    }
    let found = process.which(Caller::default(), Which { name: "tmux".to_string() }).await.ok().flatten();
    let candidates = found.into_iter().chain(TMUX_FALLBACKS.map(str::to_string));
    let ask = with_socket(socket.as_deref(), &["list-panes", "-a", "-F", PANE_FORMAT]);
    let mut answered = None;
    for cli in candidates {
        if let Some(panes) = output(process, &cli, &ask).await {
            answered = Some((cli, panes));
            break;
        }
    }
    let (cli, panes) = answered?;
    let target = find_pane(&panes, tty, pids)?;
    let clients = with_socket(socket.as_deref(), &["list-clients", "-F", CLIENT_FORMAT]);
    let client = output(process, &cli, &clients).await.and_then(|list| find_client(&list, &target.session));
    if let Some((pid, _)) = &client {
        client_chain(process, *pid, pids).await;
    }
    Some(Tmux { cli, socket, target, client_tty: client.and_then(|(_, tty)| tty) })
}

pub async fn tmux_select(process: &dyn Process, tmux: &Tmux) -> bool {
    let args = ["select-window", "-t", &tmux.target.window, ";", "select-pane", "-t", &tmux.target.pane];
    output(process, &tmux.cli, &with_socket(tmux.socket.as_deref(), &args)).await.is_some()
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

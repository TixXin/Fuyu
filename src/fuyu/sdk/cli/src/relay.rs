use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use fuyu_relay::{
    Client, Endpoint, MAX_BODY, Outcome, Request, VERSION, ancestors, home_of_program, new_id, store,
};

use crate::statusline;

const KEPT: [&str; 11] = [
    "CURSOR_VERSION",
    "ORCA_AGENT_SESSION_ID",
    "ORCA_PANE_KEY",
    "ORCA_TERMINAL_HANDLE",
    "WT_SESSION",
    "TERM_PROGRAM",
    "TMUX",
    "VSCODE_GIT_ASKPASS_NODE",
    "WEZTERM_EXECUTABLE",
    "WEZTERM_PANE",
    "CLAUDE_PROJECT_DIR",
];
const FOLDERS: [&str; 17] = [
    "CLAUDE_CONFIG_DIR",
    "CODEX_HOME",
    "XDG_CONFIG_HOME",
    "WORKBUDDY_CONFIG_DIR",
    "DSH_HOME",
    "DSH_DESKTOP_NEXT_HOME",
    "KIMI_CODE_HOME",
    "COPILOT_HOME",
    "FACTORY_HOME",
    "PI_CODING_AGENT_DIR",
    "HERMES_HOME",
    "QODER_CONFIG_DIR",
    "QODERCN_CONFIG_DIR",
    "CODEBUDDY_CONFIG_DIR",
    "QWEN_HOME",
    "MIMOCODE_HOME",
    "GROK_HOME",
];
const LIMIT: Duration = Duration::from_secs(8);
const ANSWER_LIMIT: Duration = Duration::from_secs(145);
const ASK_YOURSELF: &[u8] = br#"{"permission":"ask"}"#;

pub fn run(args: &[String]) {
    let Some((channel, rest)) = args.split_first() else { return };
    let wait = matches!(channel.as_str(), "approval" | "ask") && rest.get(1).is_none_or(|mode| mode != "activity");
    let fallback = (wait && rest.first().is_some_and(|agent| agent == "cursor")).then_some(ASK_YOURSELF);
    hook(channel, rest, wait, fallback);
    if let Some(bytes) = fallback {
        answer(bytes);
    }
}

fn answer(bytes: &[u8]) {
    static GIVEN: AtomicBool = AtomicBool::new(false);
    if !GIVEN.swap(true, Ordering::SeqCst) {
        emit(bytes);
    }
}

fn hook(channel: &str, rest: &[String], wait: bool, fallback: Option<&'static [u8]>) {
    let Ok(program) = std::env::current_exe() else { return };
    let Some(home) = home_of_program(&program) else { return };
    let agent = rest.first().map(String::as_str);
    if switched_off() || agent == Some("claudeCode") && set("CURSOR_VERSION") {
        return;
    }
    if channel != "statusline" {
        leave_after(if wait { ANSWER_LIMIT } else { LIMIT }, fallback);
    }
    let mut body = Vec::new();
    if std::io::stdin().lock().take(MAX_BODY as u64 + 4).read_to_end(&mut body).is_err() {
        return;
    }
    if body.starts_with(b"\xef\xbb\xbf") {
        body.drain(..3);
    }
    if channel == "statusline" {
        if let Some(kind) = agent {
            statusline::run(&home, kind, body);
        }
        return;
    }
    if body.len() > MAX_BODY {
        return;
    }
    let Some(request) = request(channel, rest, wait, body) else { return };
    match Client::new(Endpoint::new(&home)).send(&request) {
        Outcome::Answer(bytes) => answer(&bytes),
        Outcome::NotListening | Outcome::Stranger if !wait => {
            store(&home, &request).ok();
        }
        _ => {}
    }
}

pub fn request(channel: &str, args: &[String], wait: bool, body: Vec<u8>) -> Option<Request> {
    let env: BTreeMap<String, String> =
        KEPT.iter().chain(&FOLDERS).filter_map(|name| Some(((*name).to_owned(), std::env::var(name).ok()?))).collect();
    let cwd = std::env::current_dir().ok().map(|dir| dir.to_string_lossy().into_owned()).unwrap_or_default();
    Some(Request {
        version: VERSION,
        id: new_id().ok()?,
        channel: channel.to_owned(),
        args: args.to_vec(),
        wait,
        ancestors: ancestors(),
        cwd,
        env,
        body,
    })
}

pub fn send_report(home: &Path, request: &Request) {
    Client::new(Endpoint::new(home)).send(request);
}

pub fn emit(bytes: &[u8]) {
    let mut out = std::io::stdout().lock();
    out.write_all(bytes).and_then(|()| out.flush()).ok();
}

fn leave_after(limit: Duration, fallback: Option<&'static [u8]>) {
    thread::Builder::new()
        .spawn(move || {
            thread::sleep(limit);
            if let Some(bytes) = fallback {
                answer(bytes);
            }
            std::process::exit(0);
        })
        .ok();
}

fn set(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| !value.is_empty())
}

fn switched_off() -> bool {
    std::env::var("FUYU_AGENT_STATUS").is_ok_and(|value| value.eq_ignore_ascii_case("off"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_names_places_and_nothing_that_sounds_secret() {
        for name in FOLDERS {
            assert!(name.ends_with("_HOME") || name.ends_with("_DIR"), "{name}");
        }
        let secret = ["KEY", "TOKEN", "SECRET", "PASS", "PASSWORD", "AUTH", "CREDENTIALS", "COOKIE"];
        for name in KEPT.iter().chain(&FOLDERS).filter(|name| **name != "ORCA_PANE_KEY") {
            assert!(!name.split('_').any(|word| secret.contains(&word)), "{name}");
        }
    }
}

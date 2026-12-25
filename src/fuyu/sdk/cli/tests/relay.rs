#![cfg(any(windows, target_os = "macos"))]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc::Receiver;
use std::time::Duration;

use fuyu_relay::{Decision, Desk, Endpoint, Event, Refusal, new_id};

const SOON: Duration = Duration::from_secs(10);
const PROGRAM: &str = if cfg!(windows) { "fuyu.exe" } else { "fuyu" };

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("fuyu-cli-relay-{}", new_id().unwrap()));
        std::fs::create_dir_all(path.join("bin")).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_fuyu"), path.join("bin").join(PROGRAM)).unwrap();
        Self(path)
    }

    fn open(&self) -> (Desk, Receiver<Event>) {
        let endpoint = Endpoint::new(&self.0);
        endpoint.record_program(&std::env::current_exe().unwrap()).unwrap();
        Desk::open(&endpoint, Duration::from_secs(120)).unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn relay(home: &Path, args: &[&str], input: &str) -> std::process::Child {
    relay_in(home, args, input, &[])
}

fn relay_in(home: &Path, args: &[&str], input: &str, env: &[(&str, &str)]) -> std::process::Child {
    let mut child = relay_fed(home, args, env);
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    child
}

fn relay_fed(home: &Path, args: &[&str], env: &[(&str, &str)]) -> std::process::Child {
    Command::new(home.join("bin").join(PROGRAM))
        .arg("relay")
        .args(args)
        .env_remove("FUYU_AGENT_STATUS")
        .env_remove("CURSOR_VERSION")
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn quiet(output: &Output) -> bool {
    output.status.success() && output.stderr.is_empty()
}

#[test]
fn an_approval_prints_the_bytes_the_app_chose() {
    let home = Home::new();
    let (desk, events) = home.open();
    let child = relay(&home.0, &["approval", "claudeCode"], "\u{feff}{\"tool_name\":\"Bash\"}");
    let Event::Card(card) = events.recv_timeout(SOON).unwrap() else { panic!("no card") };
    assert_eq!(card.request.body, b"{\"tool_name\":\"Bash\"}");
    assert_eq!(card.request.args, ["claudeCode"]);
    assert!(!card.request.ancestors.is_empty());
    desk.decide(&card.request.id, &card.digest, Decision::Answer("{\"ok\":\"好\"}".into())).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(quiet(&output));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "{\"ok\":\"好\"}");
}

#[test]
fn a_report_tells_where_the_agent_runs() {
    let home = Home::new();
    let (desk, events) = home.open();
    let kept = [
        "ORCA_AGENT_SESSION_ID",
        "ORCA_PANE_KEY",
        "ORCA_TERMINAL_HANDLE",
        "WT_SESSION",
        "TERM_PROGRAM",
        "TMUX",
        "VSCODE_GIT_ASKPASS_NODE",
        "WEZTERM_EXECUTABLE",
        "WEZTERM_PANE",
        "CODEX_HOME",
        "KIMI_CODE_HOME",
        "FACTORY_HOME",
        "QODERCN_CONFIG_DIR",
    ];
    let mut env: Vec<(&str, &str)> = kept.iter().map(|name| (*name, "set")).collect();
    env.push(("FUYU_TEST_NOT_KEPT", "secret"));
    env.push(("KIMI_API_KEY", "secret"));
    let child = relay_in(&home.0, &["approval", "codex"], "{}", &env);
    let Event::Card(card) = events.recv_timeout(SOON).unwrap() else { panic!("no card") };
    assert!(kept.iter().all(|name| card.request.env.get(*name).map(String::as_str) == Some("set")), "{:?}", card.request.env);
    assert!(!card.request.env.values().any(|value| value == "secret"), "{:?}", card.request.env.keys());
    let nearest = card.request.ancestors.first().unwrap();
    assert!(nearest.pid == std::process::id() && !nearest.name.is_empty(), "{nearest:?}");
    desk.decide(&card.request.id, &card.digest, Decision::HandBack).unwrap();
    assert!(quiet(&child.wait_with_output().unwrap()));
}

#[test]
fn an_answer_for_a_relay_that_was_stopped_says_nobody_waits() {
    let home = Home::new();
    let (desk, events) = home.open();
    let mut child = relay(&home.0, &["approval", "codex"], "{}");
    let Event::Card(card) = events.recv_timeout(SOON).unwrap() else { panic!("no card") };
    child.kill().unwrap();
    child.wait().unwrap();
    std::thread::sleep(Duration::from_millis(600));
    let decided = desk.decide(&card.request.id, &card.digest, Decision::Answer(b"allow".to_vec()));
    assert_eq!(decided, Err(Refusal::Away));
}

#[test]
fn claude_code_hooks_say_nothing_when_cursor_runs_them_or_they_are_switched_off() {
    let home = Home::new();
    let (_desk, events) = home.open();
    for set in [("CURSOR_VERSION", "2.0"), ("FUYU_AGENT_STATUS", "off")] {
        for args in [["approval", "claudeCode"], ["status", "claudeCode"]] {
            let output = relay_in(&home.0, &args, "{}", &[set]).wait_with_output().unwrap();
            assert!(quiet(&output) && output.stdout.is_empty(), "{set:?}: {output:?}");
        }
    }
    assert!(events.recv_timeout(Duration::from_millis(300)).is_err());
    assert!(fuyu_relay::drain(&home.0).is_empty());
}

#[test]
fn cursor_is_always_told_to_ask_when_there_is_no_answer() {
    let home = Home::new();
    let (_desk, _events) = home.open();
    let huge = format!("{{\"command\":\"{}\"}}", "x".repeat(fuyu_relay::MAX_BODY));
    let off: &[(&str, &str)] = &[("FUYU_AGENT_STATUS", "off")];
    for (input, env) in [(huge.as_str(), &[][..]), ("{}", off)] {
        let mut child = relay_fed(&home.0, &["approval", "cursor"], env);
        let mut feed = child.stdin.take().unwrap();
        feed.write_all(input.as_bytes()).ok();
        drop(feed);
        let output = child.wait_with_output().unwrap();
        assert_eq!(String::from_utf8(output.stdout).unwrap(), r#"{"permission":"ask"}"#, "{env:?}");
    }
}

#[test]
fn without_the_app_an_approval_prints_nothing_and_a_report_is_kept() {
    let home = Home::new();
    let approval = relay(&home.0, &["approval", "codex"], "{}").wait_with_output().unwrap();
    assert!(quiet(&approval) && approval.stdout.is_empty());
    let report = relay(&home.0, &["running", "codex", "notification"], "{}").wait_with_output().unwrap();
    assert!(quiet(&report) && report.stdout.is_empty());
    let kept = fuyu_relay::drain(&home.0);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].channel, "running");
}

#[test]
fn a_report_for_an_app_it_does_not_know_is_kept() {
    let home = Home::new();
    let (_desk, events) = home.open();
    let record = serde_json::json!({ "program": std::env::temp_dir().join("not-fuyu.exe") }).to_string();
    std::fs::write(home.0.join("relay.json"), record).unwrap();
    let output = relay(&home.0, &["running", "codex", "notification"], "{}").wait_with_output().unwrap();
    assert!(quiet(&output) && output.stdout.is_empty());
    assert_eq!(fuyu_relay::drain(&home.0).len(), 1);
    assert!(events.recv_timeout(Duration::from_millis(600)).is_err());
}

#[test]
fn the_status_line_runs_the_users_own_command() {
    let home = Home::new();
    std::fs::write(home.0.join("claude-statusline-next.txt"), "echo mine").unwrap();
    let output = relay(&home.0, &["statusline", "claude"], "{}").wait_with_output().unwrap();
    assert!(quiet(&output));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "mine");
}

#[test]
fn a_stuck_status_line_command_is_cut_off_in_time() {
    let home = Home::new();
    let hang = if cfg!(windows) { "ping -n 31 127.0.0.1 >nul" } else { "sleep 30" };
    std::fs::write(home.0.join("claude-statusline-next.txt"), hang).unwrap();
    let started = std::time::Instant::now();
    let output = relay(&home.0, &["statusline", "claude"], "{}").wait_with_output().unwrap();
    assert!(started.elapsed() < Duration::from_secs(15), "took {:?}", started.elapsed());
    assert!(quiet(&output) && output.stdout.is_empty(), "{output:?}");
}

#[test]
fn a_report_leaves_by_itself_when_its_input_is_never_closed() {
    let home = Home::new();
    let mut child = Command::new(home.0.join("bin").join(PROGRAM))
        .args(["relay", "running", "codex", "notification"])
        .env_remove("FUYU_AGENT_STATUS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let open = child.stdin.take().unwrap();
    let started = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        assert!(started.elapsed() < Duration::from_secs(20), "the relay is still there");
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(open);
    let output = child.wait_with_output().unwrap();
    assert!(quiet(&output) && output.stdout.is_empty(), "{output:?}");
}

#![cfg(target_os = "macos")]

use std::fs::{self, DirBuilder};
use std::io::{Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use fuyu_relay::new_id;

const ALLOW: &str = r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#;

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        let home = std::env::temp_dir().join(format!("fuyu-cli-{}", &new_id().unwrap()[..8]));
        fs::create_dir_all(home.join("bin")).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_fuyu"), home.join("bin").join("fuyu")).unwrap();
        Self(home)
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut child = Command::new(self.0.join("bin").join("fuyu"))
            .arg("relay")
            .args(args)
            .env_remove("FUYU_AGENT_STATUS")
            .env_remove("CURSOR_VERSION")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let asked = br#"{"tool_name":"Bash","tool_input":{"command":"rm -rf /"}}"#;
        child.stdin.take().unwrap().write_all(asked).unwrap();
        child.wait_with_output().unwrap()
    }

    fn pretend_once(&self, program: &Path, answer: impl FnOnce(&mut UnixStream, &str) + Send + 'static) {
        let record = serde_json::json!({ "program": program }).to_string();
        fs::write(self.0.join("relay.json"), record).unwrap();
        let folder = fs::canonicalize(&self.0).unwrap().join("relay");
        DirBuilder::new().mode(0o700).create(&folder).unwrap();
        let listener = UnixListener::bind(folder.join("s")).unwrap();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            if let Some(id) = asked(&mut stream) {
                answer(&mut stream, &id);
            }
        });
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn asked(stream: &mut UnixStream) -> Option<String> {
    let mut sizes = [0; 8];
    stream.read_exact(&mut sizes).ok()?;
    let size = |at: usize| u32::from_le_bytes([sizes[at], sizes[at + 1], sizes[at + 2], sizes[at + 3]]) as usize;
    let (mut head, mut body) = (vec![0; size(0)], vec![0; size(4)]);
    stream.read_exact(&mut head).ok()?;
    stream.read_exact(&mut body).ok()?;
    let head: serde_json::Value = serde_json::from_slice(&head).ok()?;
    Some(head["id"].as_str()?.to_owned())
}

fn reply(id: &str, answered: bool, body: &str) -> Vec<u8> {
    let head = serde_json::json!({ "id": id, "answered": answered }).to_string();
    let mut whole = (head.len() as u32).to_le_bytes().to_vec();
    whole.extend((body.len() as u32).to_le_bytes());
    whole.extend(head.as_bytes());
    whole.extend(body.as_bytes());
    whole
}

fn me() -> PathBuf {
    std::env::current_exe().unwrap()
}

fn is_quiet(output: &Output) -> bool {
    output.status.success() && output.stderr.is_empty()
}

#[test]
fn an_app_that_goes_wrong_never_makes_it_print_an_allow() {
    type Wrong = fn(&mut UnixStream, &str);
    let wrongs: [(&str, Wrong); 5] = [
        ("it hangs up", |_, _| {}),
        ("nobody answered", |stream, id| drop(stream.write_all(&reply(id, false, ALLOW)))),
        ("another request", |stream, _| drop(stream.write_all(&reply("another", true, ALLOW)))),
        ("the allow breaks off", |stream, id| {
            let whole = reply(id, true, ALLOW);
            drop(stream.write_all(&whole[..whole.len() - 1]));
        }),
        ("not a reply at all", |stream, _| drop(stream.write_all(ALLOW.as_bytes()))),
    ];
    let runs: Vec<_> = wrongs
        .into_iter()
        .flat_map(|(wrong, does)| ["claudeCode", "codex", "cursor"].map(|agent| (wrong, does, agent)))
        .map(|(wrong, does, agent)| {
            thread::spawn(move || {
                let home = Home::new();
                home.pretend_once(&me(), does);
                (wrong, agent, home.run(&["approval", agent]))
            })
        })
        .collect();
    for run in runs {
        let (wrong, agent, output) = run.join().unwrap();
        assert!(is_quiet(&output), "{agent}, {wrong}: {output:?}");
        let printed = String::from_utf8(output.stdout).unwrap();
        let expected = if agent == "cursor" { r#"{"permission":"ask"}"# } else { "" };
        assert_eq!(printed, expected, "{agent}, {wrong}");
    }
}

#[test]
fn an_allow_from_a_program_the_app_did_not_name_is_not_printed() {
    let home = Home::new();
    home.pretend_once(Path::new("/bin/ls"), |stream, id| drop(stream.write_all(&reply(id, true, ALLOW))));
    let begun = Instant::now();
    let output = home.run(&["approval", "claudeCode"]);
    assert!(is_quiet(&output) && output.stdout.is_empty(), "{output:?}");
    assert!(begun.elapsed() < Duration::from_secs(5));
}

#[test]
fn the_same_words_from_the_named_program_are_printed() {
    let home = Home::new();
    home.pretend_once(&me(), |stream, id| {
        stream.write_all(&reply(id, true, ALLOW)).unwrap();
        stream.read_exact(&mut [0]).ok();
    });
    let output = home.run(&["approval", "claudeCode"]);
    assert!(is_quiet(&output));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), ALLOW);
}

#[test]
fn without_the_app_it_is_gone_before_the_agent_notices() {
    let home = Home::new();
    home.run(&["running", "codex", "notification"]);
    let mut took: Vec<Duration> = (0..9)
        .map(|_| {
            let begun = Instant::now();
            let output = home.run(&["approval", "claudeCode"]);
            assert!(is_quiet(&output) && output.stdout.is_empty(), "{output:?}");
            begun.elapsed()
        })
        .collect();
    took.sort();
    println!("from start to end without the app: {took:?}");
    assert!(took[4] < Duration::from_secs(1), "{took:?}");
}

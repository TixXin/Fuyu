use std::io::{Read, Write};
use std::path::Path;
use std::process::Stdio;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::{relay, shell};

const LIMIT: Duration = Duration::from_secs(8);

pub fn run(home: &Path, kind: &str, body: Vec<u8>) {
    let needs = match kind {
        "claude" => ["\"rate_limits\"", "\"used_percentage\""],
        "antigravity" => ["\"context_window\"", "\"context_window_size\""],
        _ => return,
    };
    let text = String::from_utf8_lossy(&body);
    if needs.iter().all(|needle| text.contains(needle))
        && let Some(request) = relay::request("statusline", &[kind.to_owned()], false, body.clone())
    {
        relay::send_report(home, &request);
    }
    let Ok(command) = std::fs::read_to_string(home.join(format!("{kind}-statusline-next.txt"))) else {
        return;
    };
    let command = command.trim_start_matches('\u{feff}').trim();
    let ours = [format!("fuyu-{kind}-statusline"), format!("relay statusline {kind}")];
    if command.is_empty() || ours.iter().any(|mark| command.contains(mark.as_str())) {
        return;
    }
    if let Some(output) = chain(command, body) {
        relay::emit(&output);
    }
}

fn chain(command: &str, input: Vec<u8>) -> Option<Vec<u8>> {
    let mut process = shell::running(command)?;
    process.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = process.spawn().ok()?;
    let family = shell::Family::of(&child);
    let mut stdin = child.stdin.take()?;
    thread::spawn(move || stdin.write_all(&input).ok());
    let mut stdout = child.stdout.take()?;
    let (done, read) = mpsc::channel();
    thread::spawn(move || {
        let mut output = Vec::new();
        let whole = stdout.read_to_end(&mut output).is_ok();
        done.send(whole.then_some(output)).ok();
    });
    let Ok(output) = read.recv_timeout(LIMIT) else {
        family.end(&mut child);
        return None;
    };
    child.wait().ok()?;
    output
}

use std::io::{Read, Write};
use std::path::Path;
use std::process::Stdio;
use std::thread;

use crate::{relay, shell};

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
    let mut stdin = child.stdin.take()?;
    let writer = thread::spawn(move || stdin.write_all(&input).ok());
    let mut output = Vec::new();
    child.stdout.take()?.read_to_end(&mut output).ok()?;
    child.wait().ok()?;
    writer.join().ok();
    Some(output)
}

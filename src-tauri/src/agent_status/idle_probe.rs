use std::path::PathBuf;
use std::time::Instant;

use super::harness::{ScanRoots, HARNESSES};
use super::snapshot::current_unix_millis;
use super::{
    claude_desktop, codex_threads, markers, notifications, remote_sessions, session_files, session_host, session_scan, subagents,
    third_party,
};

fn time<T>(label: &str, runs: u32, mut work: impl FnMut() -> T) -> T {
    let mut samples = Vec::new();
    let mut last = None;
    for _ in 0..runs {
        let start = Instant::now();
        last = Some(work());
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let first = samples[0];
    samples.sort_by(|a, b| a.total_cmp(b));
    let median = samples[samples.len() / 2];
    let max = samples[samples.len() - 1];
    println!("PROBE {label:<32} median {median:>9.3} ms  max {max:>9.3} ms  first {first:>9.3} ms");
    last.expect("runs > 0")
}

fn dirs() -> (PathBuf, PathBuf) {
    let home = crate::system::windows_home_dir().expect("home dir");
    let app = crate::home_dir::real_home().expect("app dir");
    (home, app)
}

#[test]
#[ignore]
fn probe_idle_polling_cost() {
    let (home, app) = dirs();
    println!("PROBE home {} app {}", home.display(), app.display());
    let runs = 30;
    let now = current_unix_millis();
    let window = 24 * 60 * 60 * 1000;

    time("status: read json", runs, || std::fs::read_to_string(app.join(super::AGENT_STATUS_FILE_NAME)).map(|s| s.len()).unwrap_or(0));
    time("status: running markers", runs, || {
        let mut snapshot = super::snapshot::default_agent_status_snapshot(String::new());
        markers::apply_agent_running_markers(&app, &mut snapshot);
    });

    let waiting = time("waiting_notifications", runs, || notifications::waiting_notifications(&app));
    time("compacting_sessions", runs, || notifications::compacting_sessions(&app, now));
    time("codex recent_threads", runs, || codex_threads::recent_threads(&home.join(".codex"), now - window).map(|t| t.len()));
    time("claude_desktop sessions", runs, || claude_desktop::sessions(&home, now - window).len());
    time("session_files", runs, || session_files::recent_session_files(&home, now, window).len());
    let roots = ScanRoots { home_dir: &home, local_app_dir: Some(&app) };
    for harness in HARNESSES {
        if let Some(read) = harness.sessions {
            let label = format!("harness {}", harness.id);
            time(&label, runs, || read(&roots, now, window).len());
        }
    }
    time("third_party", runs, || third_party::sessions(&roots, now, window).len());
    let mut sessions = time("list_sessions (whole scan)", runs, || session_scan::list_sessions(&home, Some(&app), &waiting, window));
    println!("PROBE sessions {}", sessions.len());
    time("attach_hosts", runs, || session_host::attach_hosts(&home, Some(&app), &mut sessions));
    time("remote_sessions", runs, || remote_sessions::sessions(&app, window).len());
    time("with_subagents", runs, || subagents::with_subagents(&home, sessions.clone(), now).len());
    time("local_and_remote (total)", runs, || super::host::local_and_remote(&home, &app, &app, window).len());
}

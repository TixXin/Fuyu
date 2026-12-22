use crate::system::CommandExt;
use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc, Mutex, PoisonError,
    },
    thread,
    time::{Duration, Instant},
};

use fuyu_base::user_error::UserError;
use fuyu_platform::platform::job::{self, Job};

use crate::{
    agent_status::{remote_fetch::write_island_config, remote_hosts::SshTarget},
    system::CREATE_NO_WINDOW,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Connecting,
    Connected,
    PortInUse,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    pub host: String,
    pub target: SshTarget,
    pub remote_port: u16,
    pub local_port: u16,
}

const POLL: Duration = Duration::from_millis(250);
const STABLE: Duration = Duration::from_secs(60);
const FIRST_RETRY_SECONDS: u64 = 5;
const MAX_RETRY_SECONDS: u64 = 120;

pub fn backoff(failures: u32) -> Duration {
    let doublings = failures.saturating_sub(1).min(8);
    Duration::from_secs((FIRST_RETRY_SECONDS << doublings).min(MAX_RETRY_SECONDS))
}

pub fn ssh_args(remote_port: u16, local_port: u16, destination: &str) -> Vec<String> {
    let options = [
        "BatchMode=yes",
        "ConnectTimeout=10",
        "ServerAliveInterval=10",
        "ServerAliveCountMax=3",
        "ExitOnForwardFailure=yes",
    ];
    let mut args = vec!["-N".to_string(), "-T".to_string(), "-v".to_string()];
    for option in options {
        args.extend(["-o".to_string(), option.to_string()]);
    }
    args.extend([
        "-R".to_string(),
        format!("127.0.0.1:{remote_port}:127.0.0.1:{local_port}"),
        "--".to_string(),
        destination.to_string(),
    ]);
    args
}

#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    Up,
    PortTaken,
    Said(String),
    Noise,
}

const VERBOSE_ONLY: [&str; 6] = ["debug", "OpenSSH", "**", "Authenticated to ", "Transferred: ", "Bytes per second: "];

pub fn hear(line: &str) -> Heard {
    let line = line.trim();
    if line.contains("remote forward success") {
        Heard::Up
    } else if line.contains("remote port forwarding failed") {
        Heard::PortTaken
    } else if line.is_empty() || VERBOSE_ONLY.iter().any(|start| line.starts_with(start)) {
        Heard::Noise
    } else {
        Heard::Said(line.to_string())
    }
}

pub const PORT_CHECK_SCRIPT: &str =
    "PATH=\"$PATH:/usr/sbin:/sbin\"\nss -ltn 2>/dev/null || netstat -ltn 2>/dev/null || echo FUYU_NO_PORT_TOOL\n";

pub fn port_listening(output: &str, port: u16) -> Result<bool, UserError> {
    if output.contains("FUYU_NO_PORT_TOOL") {
        return Err(UserError::new("sshTunnel.noPortTool", "Neither ss nor netstat runs on the server."));
    }
    let suffix = format!(":{port}");
    Ok(output.lines().any(|line| line.split_whitespace().any(|field| field.ends_with(&suffix))))
}

#[derive(Default)]
struct Run {
    up: bool,
    port_taken: bool,
    said: String,
}

fn set(status: &Mutex<Status>, next: Status) {
    *status.lock().unwrap_or_else(PoisonError::into_inner) = next;
}

static LIVE: AtomicUsize = AtomicUsize::new(0);

struct Live;

impl Live {
    fn new() -> Self {
        LIVE.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn live() -> usize {
    LIVE.load(Ordering::SeqCst)
}

pub fn supervise(app_dir: &Path, spec: &Spec, status: &Mutex<Status>, stop: &mpsc::Receiver<()>) {
    let _live = Live::new();
    let mut failures = 0u32;
    loop {
        set(status, Status::Connecting);
        let started = Instant::now();
        let Some((ended, was_up)) = run_once(app_dir, spec, status, stop) else { return };
        if was_up && started.elapsed() >= STABLE {
            failures = 0;
        }
        failures = failures.saturating_add(1);
        set(status, ended);
        if !matches!(stop.recv_timeout(backoff(failures)), Err(mpsc::RecvTimeoutError::Timeout)) {
            return;
        }
    }
}

fn run_once(app_dir: &Path, spec: &Spec, status: &Mutex<Status>, stop: &mpsc::Receiver<()>) -> Option<(Status, bool)> {
    let failed = |error: String| Some((Status::Failed(error), false));
    let config = match write_island_config(app_dir, &format!("tunnel-{}", spec.host), &spec.target, None) {
        Ok(config) => config,
        Err(error) => return failed(error),
    };
    let mut command = Command::new("ssh");
    command
        .arg("-F")
        .arg(&config)
        .args(ssh_args(spec.remote_port, spec.local_port, &spec.target.destination))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW | job::START_SUSPENDED);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return failed(format!("Failed to start ssh: {error}")),
    };
    let _job = match Job::new().and_then(|job| job.assign(&child).map(|()| job)).and_then(|job| job::resume(child.id()).map(|()| job)) {
        Ok(job) => job,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return failed(error);
        }
    };
    let run = Arc::new(Mutex::new(Run::default()));
    if let Some(stderr) = child.stderr.take() {
        let run = Arc::clone(&run);
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let mut run = run.lock().unwrap_or_else(PoisonError::into_inner);
                match hear(&line) {
                    Heard::Up => run.up = true,
                    Heard::PortTaken => run.port_taken = true,
                    Heard::Said(said) => run.said = said,
                    Heard::Noise => {}
                }
            }
        });
    }
    let mut shown_up = false;
    loop {
        if !matches!(stop.recv_timeout(POLL), Err(mpsc::RecvTimeoutError::Timeout)) {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        if !shown_up && run.lock().unwrap_or_else(PoisonError::into_inner).up {
            shown_up = true;
            set(status, Status::Connected);
        }
        match child.try_wait() {
            Ok(None) => continue,
            Ok(Some(exit)) => {
                thread::sleep(Duration::from_millis(150));
                let run = run.lock().unwrap_or_else(PoisonError::into_inner);
                let ended = if run.port_taken {
                    Status::PortInUse
                } else {
                    let code = exit.code().map_or_else(|| "was stopped".to_string(), |code| format!("exited with {code}"));
                    Status::Failed(if run.said.is_empty() { format!("ssh {code}") } else { format!("ssh {code}: {}", run.said) })
                };
                return Some((ended, run.up));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return failed(format!("Lost track of ssh: {error}"));
            }
        }
    }
}

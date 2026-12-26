use fuyu_plugin::api::Caller;
use fuyu_plugin::{Env, Watch};
use fuyu_system_machine::process::{Kept, Run, Said};
use serde::{Deserialize, Serialize};

use crate::hosts::{SshTarget, is_valid_alias};
use crate::services::Runner;
use crate::ssh_config::exit_reason;

pub const MAX_TUNNELS: usize = 32;
pub const MIN_REMOTE_PORT: u16 = 1024;
pub const STABLE_MS: u64 = 60_000;
pub const FIRST_RETRY_SECS: u64 = 5;
pub const MAX_RETRY_SECS: u64 = 120;
const PORT_CHECK_TIMEOUT_MS: u64 = 15_000;

pub const PORT_CHECK_SCRIPT: &str = "PATH=\"$PATH:/usr/sbin:/sbin\"\nss -ltn 2>/dev/null || netstat -ltn 2>/dev/null || echo FUYU_NO_PORT_TOOL\n";

const VERBOSE_ONLY: [&str; 6] = [
    "debug",
    "OpenSSH",
    "**",
    "Authenticated to ",
    "Transferred: ",
    "Bytes per second: ",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostTunnel {
    pub host: String,
    pub enabled: bool,
    pub remote_port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TunnelProblem {
    InvalidHost(String),
    NeedPort(String),
    InvalidRemotePort,
    TooMany(usize),
}

impl TunnelProblem {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidHost(_) => "remoteHosts.host",
            Self::NeedPort(_) => "sshTunnel.needPort",
            Self::InvalidRemotePort => "sshTunnel.remotePort",
            Self::TooMany(_) => "sshTunnel.tooMany",
        }
    }

    pub fn words(&self, env: &Env) -> String {
        match self {
            Self::InvalidHost(host) => env.tf("error.host", &[("host", host)]),
            Self::NeedPort(host) => env.tf("error.needRemotePort", &[("host", host)]),
            Self::InvalidRemotePort => env.tf("error.remotePort", &[("min", &MIN_REMOTE_PORT)]),
            Self::TooMany(max) => env.tf("error.tooManyTunnels", &[("max", max)]),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortCheckProblem {
    NoPortTool,
    Failed(String),
}

impl PortCheckProblem {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoPortTool => "sshTunnel.noPortTool",
            Self::Failed(_) => "sshTunnel.portCheck",
        }
    }

    pub fn words(&self, env: &Env) -> String {
        match self {
            Self::NoPortTool => env.t("error.noPortTool").to_owned(),
            Self::Failed(reason) => env.tf("error.portCheckFailed", &[("reason", reason)]),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum LiveState {
    #[default]
    Off,
    Connecting,
    Connected,
    PortInUse,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortQuestion {
    pub port: u16,
    pub unchecked: Option<PortCheckProblem>,
}

#[derive(Debug, Clone, Default)]
pub struct TunnelRuntime {
    pub check_seq: u64,
    pub checking: Option<u16>,
    pub question: Option<PortQuestion>,
    pub draft_port: Option<String>,
    pub invalid_port: bool,
    pub run_seq: u64,
    pub state: LiveState,
    pub kept: Option<Kept>,
    pub story: Story,
    pub listening: Option<Watch>,
    pub local_port: Option<u16>,
    pub failures: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    Up,
    PortTaken,
    Said(String),
    Noise,
}

pub fn parse_remote_port(raw: &str) -> Result<Option<u16>, TunnelProblem> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(TunnelProblem::InvalidRemotePort);
    }
    let port: u16 = trimmed
        .parse()
        .map_err(|_| TunnelProblem::InvalidRemotePort)?;
    if port < MIN_REMOTE_PORT {
        return Err(TunnelProblem::InvalidRemotePort);
    }
    Ok(Some(port))
}

pub fn export_line(remote_port: u16) -> String {
    let url = format!("http://127.0.0.1:{remote_port}");
    format!("export http_proxy={url} https_proxy={url} HTTPS_PROXY={url}")
}

pub fn backoff_ms(failures: u32) -> u64 {
    let doublings = failures.saturating_sub(1).min(8);
    let secs = (FIRST_RETRY_SECS << doublings).min(MAX_RETRY_SECS);
    secs * 1_000
}

pub fn ssh_args(remote_port: u16, local_port: u16, destination: &str) -> Vec<String> {
    let options = [
        "BatchMode=yes",
        "ConnectTimeout=10",
        "ServerAliveInterval=10",
        "ServerAliveCountMax=3",
        "ExitOnForwardFailure=yes",
        "ControlMaster=no",
        "ControlPath=none",
    ];
    let mut args = vec!["-N".to_owned(), "-T".to_owned(), "-v".to_owned()];
    for option in options {
        args.push("-o".to_owned());
        args.push(option.to_owned());
    }
    args.extend([
        "-R".to_owned(),
        format!("127.0.0.1:{remote_port}:127.0.0.1:{local_port}"),
        "--".to_owned(),
        destination.to_owned(),
    ]);
    args
}

pub fn ssh_args_with_config(
    config_file: Option<&str>,
    remote_port: u16,
    local_port: u16,
    destination: &str,
) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(config) = config_file {
        args.push("-F".to_owned());
        args.push(config.to_owned());
    }
    args.extend(ssh_args(remote_port, local_port, destination));
    args
}

pub fn hear(line: &str) -> Heard {
    let trimmed = line.trim();
    if trimmed.contains("remote forward success") {
        Heard::Up
    } else if trimmed.contains("remote port forwarding failed") {
        Heard::PortTaken
    } else if trimmed.is_empty() || VERBOSE_ONLY.iter().any(|prefix| trimmed.starts_with(prefix)) {
        Heard::Noise
    } else {
        Heard::Said(trimmed.to_owned())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Story {
    pub up: bool,
    pub heard: u64,
    port_taken: bool,
    last_said: String,
}

impl Story {
    pub fn hear(&mut self, said: &Said) {
        let missed_the_start = self.heard == 0 && said.seq > 1;
        self.up |= missed_the_start;
        self.heard = said.seq;
        match hear(&said.line) {
            Heard::Up => self.up = true,
            Heard::PortTaken => self.port_taken = true,
            Heard::Said(words) => self.last_said = words,
            Heard::Noise => {}
        }
    }

    pub fn end(&self, code: Option<i32>) -> LiveState {
        if self.port_taken {
            return LiveState::PortInUse;
        }
        let exit_words = match code {
            Some(code) => format!("exited with {code}"),
            None => "was stopped".to_owned(),
        };
        LiveState::Failed(if self.last_said.is_empty() {
            format!("ssh {exit_words}")
        } else {
            format!("ssh {exit_words}: {}", self.last_said)
        })
    }
}

pub fn port_listening(output: &str, port: u16) -> Result<bool, PortCheckProblem> {
    if output.contains("FUYU_NO_PORT_TOOL") {
        return Err(PortCheckProblem::NoPortTool);
    }
    let suffix = format!(":{port}");
    Ok(output.lines().any(|line| {
        line.split_whitespace().any(|field| {
            let Some(prefix) = field.strip_suffix(&suffix) else {
                return false;
            };
            !prefix.is_empty()
        })
    }))
}

pub async fn check_remote_port(
    process: &dyn Runner,
    target: &SshTarget,
    remote_port: u16,
) -> Result<bool, PortCheckProblem> {
    let mut args = vec![
        "-o".to_owned(),
        "BatchMode=yes".to_owned(),
        "-o".to_owned(),
        "ConnectTimeout=10".to_owned(),
        "-o".to_owned(),
        "ServerAliveInterval=5".to_owned(),
        "-o".to_owned(),
        "ServerAliveCountMax=3".to_owned(),
        "-T".to_owned(),
        "-o".to_owned(),
        "ClearAllForwardings=yes".to_owned(),
    ];
    if let Some(port) = target.port {
        args.push("-p".to_owned());
        args.push(port.to_string());
    }
    args.extend(["--".to_owned(), target.destination.clone(), "sh -s".to_owned()]);
    let run = Run {
        program: "ssh".to_owned(),
        args,
        stdin: Some(PORT_CHECK_SCRIPT.to_owned()),
        timeout_ms: Some(PORT_CHECK_TIMEOUT_MS),
        ..Run::default()
    };
    let output = process
        .run(Caller::default(), run)
        .await
        .map_err(|failure| PortCheckProblem::Failed(failure.message))?;
    if output.code != Some(0) {
        return Err(PortCheckProblem::Failed(exit_reason(&output)));
    }
    port_listening(&output.stdout, remote_port)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TunnelBook {
    pub hosts: Vec<HostTunnel>,
}

impl TunnelBook {
    pub fn tidy(&mut self) {
        let mut clean = Vec::new();
        for entry in std::mem::take(&mut self.hosts) {
            let trimmed = entry.host.trim();
            if is_valid_alias(trimmed)
                && entry.remote_port >= MIN_REMOTE_PORT
                && !clean.iter().any(|known: &HostTunnel| known.host == trimmed)
                && clean.len() < MAX_TUNNELS
            {
                clean.push(HostTunnel {
                    host: trimmed.to_owned(),
                    enabled: entry.enabled,
                    remote_port: entry.remote_port,
                });
            }
        }
        self.hosts = clean;
    }

    pub fn get(&self, host: &str) -> Option<&HostTunnel> {
        self.hosts.iter().find(|entry| entry.host == host)
    }

    pub fn any_enabled(&self) -> bool {
        self.hosts.iter().any(|entry| entry.enabled)
    }

    pub fn remote_proxy(&self, host: &str) -> Option<String> {
        self.get(host)
            .filter(|entry| entry.enabled)
            .map(|entry| format!("http://127.0.0.1:{}", entry.remote_port))
    }

    pub fn names(&self) -> Vec<String> {
        self.hosts.iter().map(|entry| entry.host.clone()).collect()
    }

    pub fn set(
        &mut self,
        host: &str,
        enabled: bool,
        remote_port: Option<u16>,
    ) -> Result<(), TunnelProblem> {
        let trimmed = host.trim();
        if !is_valid_alias(trimmed) {
            return Err(TunnelProblem::InvalidHost(trimmed.to_owned()));
        }
        let at = self.hosts.iter().position(|known| known.host == trimmed);
        match (remote_port, at) {
            (None, _) if enabled => return Err(TunnelProblem::NeedPort(trimmed.to_owned())),
            (None, Some(index)) => {
                self.hosts.remove(index);
            }
            (None, None) => {}
            (Some(port), _) if port < MIN_REMOTE_PORT => {
                return Err(TunnelProblem::InvalidRemotePort);
            }
            (Some(port), Some(index)) => {
                self.hosts[index] = HostTunnel {
                    host: trimmed.to_owned(),
                    enabled,
                    remote_port: port,
                };
            }
            (Some(_), None) if self.hosts.len() >= MAX_TUNNELS => {
                return Err(TunnelProblem::TooMany(MAX_TUNNELS));
            }
            (Some(port), None) => {
                self.hosts.push(HostTunnel {
                    host: trimmed.to_owned(),
                    enabled,
                    remote_port: port,
                });
            }
        }
        Ok(())
    }
}

use std::{fmt, path::Path};

use super::BalanceState;
use crate::home_dir::{credits_log, panic_log::now_text};

const MAX_CODE_BYTES: usize = 40;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Step {
    #[default]
    EndpointFile,
    Pipe,
    Peer,
    Handshake,
    Channel,
    Summary,
    EnterpriseUsage,
}

impl Step {
    const fn name(self) -> &'static str {
        match self {
            Self::EndpointFile => "endpoint-file",
            Self::Pipe => "pipe",
            Self::Peer => "peer",
            Self::Handshake => "handshake",
            Self::Channel => "channel",
            Self::Summary => "summary",
            Self::EnterpriseUsage => "enterprise-usage",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Trace {
    step: Step,
    cause: Option<String>,
}

impl Trace {
    pub(super) fn enter(&mut self, step: Step) {
        self.step = step;
        self.cause = None;
    }

    pub(super) fn io(&mut self, error: &std::io::Error) {
        self.cause = Some(match error.raw_os_error() {
            Some(code) => format!("{:?}/os-{code}", error.kind()),
            None => format!("{:?}", error.kind()),
        });
    }

    pub(super) fn http(&mut self, status: u64) {
        self.cause = Some(format!("http-{status}"));
    }

    pub(super) fn refusal(&mut self, code: Option<&str>) {
        let known = code.filter(|code| {
            !code.is_empty() && code.len() <= MAX_CODE_BYTES && code.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
        });
        self.cause = Some(known.map_or_else(|| "refused".to_string(), |code| format!("refused-{code}")));
    }

    pub(super) fn timed_out(&mut self) {
        self.cause = Some("timeout".to_string());
    }
}

impl fmt::Display for Trace {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "step={} cause={}", self.step.name(), self.cause.as_deref().unwrap_or("-"))
    }
}

pub(super) fn line(time: &str, version: &str, state: BalanceState, trace: &Trace) -> String {
    let name = state.name();
    if state == BalanceState::Ready {
        format!("{time} v{version} state={name}\n")
    } else {
        format!("{time} v{version} state={name} {trace}\n")
    }
}

pub(super) fn record(home: Option<&Path>, state: BalanceState, trace: &Trace) {
    if let Some(home) = home {
        credits_log::append(home, &line(&now_text(), crate::APP_VERSION, state, trace));
    }
}

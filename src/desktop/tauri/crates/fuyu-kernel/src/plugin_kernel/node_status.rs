use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError};

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum NodeStatus {
    Checking,
    Downloading {
        downloaded: u64,
        total: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        source: Option<String>,
    },
    Failed {
        error: String,
        cause: FailureCause,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        tried: Vec<TriedNode>,
    },
    Ready,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TriedNode {
    path: String,
    #[serde(flatten)]
    reason: TriedReason,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "reason", rename_all = "camelCase")]
pub enum TriedReason {
    Shared,
    Relative,
    Old { version: String, minimum: String },
    Broken { detail: String },
}

fn tried_node((path, reason): plugin_base::TriedNode) -> Option<TriedNode> {
    let reason = match reason {
        plugin_base::Unusable::Missing => return None,
        plugin_base::Unusable::Shared => TriedReason::Shared,
        plugin_base::Unusable::Relative => TriedReason::Relative,
        plugin_base::Unusable::TooOld { version, minimum } => TriedReason::Old { version: version.to_string(), minimum: minimum.to_string() },
        plugin_base::Unusable::Broken(detail) => TriedReason::Broken { detail },
    };
    Some(TriedNode { path: path.display().to_string(), reason })
}

impl From<plugin_base::NodeFailure> for NodeStatus {
    fn from(failure: plugin_base::NodeFailure) -> Self {
        Self::Failed { error: failure.summary, cause: failure.cause.into(), tried: failure.tried.into_iter().filter_map(tried_node).collect() }
    }
}

pub fn source_host(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let after_scheme = trimmed.split_once("://").map(|(_, rest)| rest).unwrap_or(trimmed);
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit_once('@').map(|(_, rest)| rest).unwrap_or(authority);
    let host = if host_port.starts_with('[') {
        host_port.split(']').next().map(|value| value.trim_start_matches('[')).unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let clean = host.trim();
    if clean.is_empty() { None } else { Some(clean.to_owned()) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FailureCause {
    Network,
    Disk,
    Other,
}

impl From<plugin_base::FailureCause> for FailureCause {
    fn from(cause: plugin_base::FailureCause) -> Self {
        match cause {
            plugin_base::FailureCause::Network => Self::Network,
            plugin_base::FailureCause::Disk => Self::Disk,
            plugin_base::FailureCause::Other => Self::Other,
        }
    }
}

#[derive(Debug)]
struct Shared {
    status: NodeStatus,
    retry: bool,
    stopping: bool,
}

#[derive(Debug)]
pub struct NodeGate {
    shared: Mutex<Shared>,
    wake: Condvar,
}

impl Default for NodeGate {
    fn default() -> Self {
        Self { shared: Mutex::new(Shared { status: NodeStatus::Checking, retry: false, stopping: false }), wake: Condvar::new() }
    }
}

impl NodeGate {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set(&self, status: NodeStatus) {
        self.lock().status = status;
    }

    pub fn current(&self) -> NodeStatus {
        self.lock().status.clone()
    }

    pub fn retry(&self) -> bool {
        let mut shared = self.lock();
        if shared.stopping || !matches!(shared.status, NodeStatus::Failed { .. }) {
            return false;
        }
        shared.status = NodeStatus::Checking;
        shared.retry = true;
        self.wake.notify_all();
        true
    }

    pub fn wait_for_retry(&self) -> bool {
        let mut shared = self.lock();
        while !shared.retry && !shared.stopping {
            shared = self.wake.wait(shared).unwrap_or_else(PoisonError::into_inner);
        }
        shared.retry = false;
        !shared.stopping
    }

    pub fn stop(&self) {
        self.lock().stopping = true;
        self.wake.notify_all();
    }

    pub fn resume(&self) {
        self.lock().stopping = false;
    }
}

static GATE: OnceLock<NodeGate> = OnceLock::new();

pub fn gate() -> &'static NodeGate {
    GATE.get_or_init(NodeGate::default)
}

pub fn current() -> Option<NodeStatus> {
    GATE.get().map(NodeGate::current)
}

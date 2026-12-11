use std::collections::VecDeque;

use serde::Serialize;

use super::{Bounds, ElementId, NativeNode, NativeWindow};

const MAX_GENERATIONS: usize = 16;

const BLOCKED_BUNDLES: &[&str] = &[
    "1password",
    "1password 7",
    "1password8",
    "bitwarden",
    "keepass",
    "keepassxc",
    "keepassx",
    "enpass",
    "keychain access",
    "passwords",
    "system settings",
    "system preferences",
    "securityagent",
    "coreservicesuiagent",
    "consent",
    "credentialuibroker",
    "credui",
    "lockapp",
    "logonui",
    "useraccountcontrolsettings",
];

const BLOCKED_NAMES: &[&str] = &["1password", "bitwarden", "keepass", "enpass", "keychain access", "钥匙串访问", "密码管理"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) enum ComputerErrorCode {
    #[serde(rename = "STALE_REF")]
    StaleRef,
    #[serde(rename = "SCREEN_LOCKED")]
    ScreenLocked,
    #[serde(rename = "RESTRICTED_APP")]
    RestrictedApp,
    #[serde(rename = "NO_PERMISSION")]
    NoPermission,
    #[serde(rename = "RATE_LIMITED")]
    RateLimited,
    #[serde(rename = "WINDOW_GONE")]
    WindowGone,
    #[serde(rename = "UNSUPPORTED")]
    Unsupported,
    #[serde(rename = "FAILED")]
    Failed,
}

impl ComputerErrorCode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::StaleRef => "STALE_REF",
            Self::ScreenLocked => "SCREEN_LOCKED",
            Self::RestrictedApp => "RESTRICTED_APP",
            Self::NoPermission => "NO_PERMISSION",
            Self::RateLimited => "RATE_LIMITED",
            Self::WindowGone => "WINDOW_GONE",
            Self::Unsupported => "UNSUPPORTED",
            Self::Failed => "FAILED",
        }
    }
}

fn file_stem(path: &str) -> String {
    let last = path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(path);
    let lowered = last.to_lowercase();
    for suffix in [".app", ".exe"] {
        if let Some(stem) = lowered.strip_suffix(suffix) {
            return stem.to_owned();
        }
    }
    lowered
}

pub(crate) fn is_restricted_app(window: &NativeWindow, own_pid: u32) -> bool {
    if window.pid == own_pid {
        return true;
    }
    let stem = file_stem(&window.bundle_or_exe);
    if BLOCKED_BUNDLES.contains(&stem.as_str()) {
        return true;
    }
    let bundle = window.bundle_or_exe.to_lowercase();
    if bundle.contains("/1password") || bundle.contains("\\1password") || bundle.contains("com.apple.securityagent") {
        return true;
    }
    let name = window.app_name.to_lowercase();
    BLOCKED_NAMES.iter().any(|blocked| name.contains(blocked))
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RefTarget {
    pub(crate) path: Vec<u32>,
    pub(crate) role: String,
    pub(crate) name: String,
    pub(crate) bounds: Bounds,
    pub(crate) origin: (f64, f64),
    pub(crate) identity: Option<ElementId>,
}

impl RefTarget {
    pub(crate) fn of(window: &NativeWindow, node: &NativeNode) -> Self {
        Self {
            path: node.path.clone(),
            role: node.role.clone(),
            name: node.name.clone(),
            bounds: node.bounds,
            origin: (window.bounds.x, window.bounds.y),
            identity: node.identity.clone(),
        }
    }
}

#[derive(Debug)]
struct Generation {
    id: String,
    plugin_id: String,
    window_id: u64,
    refs: Vec<RefTarget>,
}

#[derive(Debug)]
pub(crate) struct RefTable {
    next: u64,
    generations: VecDeque<Generation>,
}

pub(crate) fn ref_name(index: usize) -> String {
    format!("@e{}", index + 1)
}

fn ref_index(reference: &str) -> Option<usize> {
    let number: usize = reference.strip_prefix("@e")?.parse().ok()?;
    number.checked_sub(1)
}

impl RefTable {
    pub(crate) const fn new() -> Self {
        Self { next: 0, generations: VecDeque::new() }
    }

    pub(crate) fn record(&mut self, plugin_id: &str, window: &NativeWindow, nodes: &[NativeNode]) -> String {
        let window_id = window.id;
        self.next += 1;
        let id = format!("g{}", self.next);
        self.generations
            .retain(|generation| !(generation.plugin_id == plugin_id && generation.window_id == window_id));
        self.generations.push_back(Generation {
            id: id.clone(),
            plugin_id: plugin_id.to_owned(),
            window_id,
            refs: nodes.iter().map(|node| RefTarget::of(window, node)).collect(),
        });
        while self.generations.len() > MAX_GENERATIONS {
            self.generations.pop_front();
        }
        id
    }

    pub(crate) fn resolve(
        &self,
        plugin_id: &str,
        generation_id: &str,
        window_id: u64,
        reference: &str,
    ) -> Result<RefTarget, ComputerErrorCode> {
        let generation = self
            .generations
            .iter()
            .find(|generation| generation.id == generation_id && generation.plugin_id == plugin_id)
            .ok_or(ComputerErrorCode::StaleRef)?;
        if generation.window_id != window_id {
            return Err(ComputerErrorCode::StaleRef);
        }
        let index = ref_index(reference).ok_or(ComputerErrorCode::StaleRef)?;
        generation.refs.get(index).cloned().ok_or(ComputerErrorCode::StaleRef)
    }

    pub(crate) fn forget_plugin(&mut self, plugin_id: &str) -> usize {
        let before = self.generations.len();
        self.generations.retain(|generation| generation.plugin_id != plugin_id);
        before - self.generations.len()
    }

    pub(crate) fn forget_all(&mut self) {
        self.generations.clear();
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

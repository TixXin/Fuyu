use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResetProvider {
    Codex,
    Antigravity,
    Claude,
}

impl ResetProvider {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
            Self::Claude => "claude",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResetEventKind {
    GlobalResetCompleted,
    GlobalResetScheduled,
    BankedResetGranted,
    BankedResetExpiring,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResetConfidence {
    Confirmed,
    Provisional,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficialResetEvent {
    pub id: String,
    pub provider: ResetProvider,
    pub kind: ResetEventKind,
    pub confidence: ResetConfidence,
    pub announced_at: i64,
    pub effective_at: Option<i64>,
    pub expires_at: Option<i64>,
    pub plans: Vec<String>,
    pub models: Vec<String>,
    pub title: String,
    pub summary: String,
    pub source_url: Option<String>,
    pub redeem_url: Option<String>,
    pub source_author: Option<String>,
    pub source_name: String,
    pub lead_minutes: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetFeedSnapshot {
    pub events: Vec<OfficialResetEvent>,
    pub checked_at: Option<i64>,
    pub last_ok_at: Option<i64>,
    pub source: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetFeedCheckResult {
    pub snapshot: ResetFeedSnapshot,
    pub fresh_events: Vec<OfficialResetEvent>,
    pub baseline_initialized: bool,
}

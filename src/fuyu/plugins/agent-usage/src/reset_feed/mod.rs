pub mod parse;

use serde::{Deserialize, Serialize};

use crate::{
    host::{Facts, Host},
    http,
    pace::{HOUR, MINUTE},
};

pub use parse::{
    AllResetsParsed, action_url, canonical_event_id, extract_x_post_id, is_safe_https_url,
    merge_and_dedup, parse_allresets_status, parse_claude_reset_status, parse_schema_v1_status,
    parse_timestamp_ms,
};

const ALLRESETS_URL: &str = "https://allresets.com/api/v1/status";
const CODEX_FALLBACK_URL: &str = "https://didcodexreset.com/api/status.json";
const AGY_FALLBACK_URL: &str = "https://agyreset.com/api/status.json";
const CLAUDE_FALLBACK_URL: &str = "https://claude-reset.com/api/v1/status";
const TIMEOUT_MS: u32 = 8_000;
const MANUAL_MIN_GAP_MS: i64 = MINUTE;
const BASE_BACKOFF_MS: i64 = 2 * MINUTE;
const MAX_BACKOFF_MS: i64 = HOUR;
const MAX_TRACKED_IDS: usize = 500;
const FRESH_WINDOW_MS: i64 = 7 * 86_400_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResetProvider {
    Codex,
    Antigravity,
    Claude,
}

impl ResetProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
            Self::Claude => "claude",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
            Self::Claude => "Claude",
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
#[serde(default, rename_all = "camelCase")]
pub struct Snapshot {
    pub events: Vec<OfficialResetEvent>,
    pub checked_at: Option<i64>,
    pub last_ok_at: Option<i64>,
    pub source: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub initialized: bool,
    pub seen_ids: Vec<String>,
    pub fired_reminders: Vec<String>,
    pub snapshot: Snapshot,
    pub last_attempt_ms: i64,
    pub next_allowed_ms: i64,
    pub failures: u32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Filter {
    pub claude: bool,
    pub codex: bool,
    pub antigravity: bool,
    pub completed: bool,
    pub scheduled: bool,
    pub banked: bool,
}

impl Filter {
    pub fn matches(&self, event: &OfficialResetEvent) -> bool {
        let provider_on = match event.provider {
            ResetProvider::Claude => self.claude,
            ResetProvider::Codex => self.codex,
            ResetProvider::Antigravity => self.antigravity,
        };
        if !provider_on {
            return false;
        }
        match event.kind {
            ResetEventKind::GlobalResetCompleted => self.completed,
            ResetEventKind::GlobalResetScheduled => self.scheduled,
            ResetEventKind::BankedResetGranted | ResetEventKind::BankedResetExpiring => self.banked,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    pub interval_ms: i64,
    pub proxy_setting: String,
    pub manual: bool,
    pub now: i64,
}

fn push_unique_capped(list: &mut Vec<String>, item: String) -> bool {
    if list.iter().any(|existing| existing == &item) {
        return false;
    }
    list.push(item);
    if list.len() > MAX_TRACKED_IDS {
        let excess = list.len() - MAX_TRACKED_IDS;
        list.drain(..excess);
    }
    true
}

fn upcoming_bucket_minutes(remaining_ms: i64) -> Option<u32> {
    if remaining_ms <= 0 {
        return None;
    }
    let minutes = (remaining_ms + MINUTE - 1) / MINUTE;
    if minutes <= 30 {
        Some(30)
    } else if minutes <= 60 {
        Some(60)
    } else {
        None
    }
}

fn expiring_bucket_hours(remaining_ms: i64) -> Option<u32> {
    if remaining_ms <= 0 {
        return None;
    }
    let hours = (remaining_ms + HOUR - 1) / HOUR;
    if hours <= 1 {
        Some(1)
    } else if hours <= 24 {
        Some(24)
    } else if hours <= 72 {
        Some(72)
    } else {
        None
    }
}

pub fn evaluate_fresh_events(
    state: &mut State,
    incoming: &[OfficialResetEvent],
    now_ms: i64,
) -> Vec<OfficialResetEvent> {
    if !state.initialized {
        state.initialized = true;
        for event in incoming {
            push_unique_capped(&mut state.seen_ids, event.id.clone());
            if event.kind == ResetEventKind::GlobalResetScheduled
                && let Some(effective_at) = event.effective_at
                && let Some(bucket) = upcoming_bucket_minutes(effective_at - now_ms)
            {
                for mark in [60u32, 30] {
                    if mark >= bucket {
                        push_unique_capped(
                            &mut state.fired_reminders,
                            format!("upcoming:{}:{mark}", event.id),
                        );
                    }
                }
            }
            if event.kind == ResetEventKind::BankedResetGranted
                && let Some(expires_at) = event.expires_at
                && let Some(bucket) = expiring_bucket_hours(expires_at - now_ms)
            {
                for mark in [72u32, 24, 1] {
                    if mark >= bucket {
                        push_unique_capped(
                            &mut state.fired_reminders,
                            format!("expiring:{}:{mark}", event.id),
                        );
                    }
                }
            }
        }
        return Vec::new();
    }

    let mut fresh = Vec::new();
    for event in incoming {
        let is_new = push_unique_capped(&mut state.seen_ids, event.id.clone());
        let within_fresh = now_ms.saturating_sub(event.announced_at) <= FRESH_WINDOW_MS;
        if is_new && within_fresh {
            let expired_offer = event.kind == ResetEventKind::BankedResetGranted
                && event.expires_at.is_some_and(|exp| exp <= now_ms);
            if !expired_offer {
                fresh.push(event.clone());
            }
        }
        if event.kind == ResetEventKind::GlobalResetScheduled
            && let Some(effective_at) = event.effective_at
            && let Some(bucket) = upcoming_bucket_minutes(effective_at - now_ms)
        {
            let key = format!("upcoming:{}:{bucket}", event.id);
            if push_unique_capped(&mut state.fired_reminders, key) {
                for broader in [60u32, 30] {
                    if broader > bucket {
                        push_unique_capped(
                            &mut state.fired_reminders,
                            format!("upcoming:{}:{broader}", event.id),
                        );
                    }
                }
                let mut reminder = event.clone();
                reminder.lead_minutes = Some(bucket);
                fresh.push(reminder);
            }
        }
        if event.kind == ResetEventKind::BankedResetGranted
            && let Some(expires_at) = event.expires_at
            && let Some(bucket) = expiring_bucket_hours(expires_at - now_ms)
        {
            let key = format!("expiring:{}:{bucket}", event.id);
            if push_unique_capped(&mut state.fired_reminders, key) {
                for broader in [72u32, 24, 1] {
                    if broader > bucket {
                        push_unique_capped(
                            &mut state.fired_reminders,
                            format!("expiring:{}:{broader}", event.id),
                        );
                    }
                }
                let mut expiring = event.clone();
                expiring.id = format!("{}:expiring:{bucket}h", event.id);
                expiring.kind = ResetEventKind::BankedResetExpiring;
                expiring.lead_minutes = Some(bucket * 60);
                fresh.push(expiring);
            }
        }
    }
    fresh
}

pub fn active_events<'a>(
    snapshot: &'a Snapshot,
    filter: &Filter,
    now_ms: i64,
) -> Vec<&'a OfficialResetEvent> {
    snapshot
        .events
        .iter()
        .filter(|event| filter.matches(event))
        .filter(|event| match event.kind {
            ResetEventKind::GlobalResetCompleted => {
                now_ms.saturating_sub(event.announced_at) <= FRESH_WINDOW_MS
            }
            ResetEventKind::GlobalResetScheduled => event.effective_at.map_or(
                now_ms.saturating_sub(event.announced_at) <= FRESH_WINDOW_MS,
                |at| at > now_ms,
            ),
            ResetEventKind::BankedResetGranted | ResetEventKind::BankedResetExpiring => {
                event.expires_at.map_or(
                    now_ms.saturating_sub(event.announced_at) <= FRESH_WINDOW_MS,
                    |at| at > now_ms,
                )
            }
        })
        .take(3)
        .collect()
}

async fn fetch_text(host: &Host, url: &str, proxy: Option<&str>) -> Result<String, String> {
    let headers = vec![
        ("Accept".to_owned(), "application/json".to_owned()),
        ("User-Agent".to_owned(), "Fuyu/reset-feed".to_owned()),
    ];
    let mut request = http::through(
        http::get(url.to_owned(), headers, TIMEOUT_MS),
        proxy.map(str::to_owned),
    );
    request.no_redirect = false;
    let answer = http::send(&*host.net, request)
        .await
        .ok_or_else(|| "network".to_owned())?;
    if !answer.ok() {
        return Err(format!("HTTP {}", answer.status));
    }
    Ok(answer.body)
}

async fn fetch_fallback(
    host: &Host,
    provider: ResetProvider,
    proxy: Option<&str>,
) -> Result<(Vec<OfficialResetEvent>, &'static str), String> {
    match provider {
        ResetProvider::Codex => {
            let body = fetch_text(host, CODEX_FALLBACK_URL, proxy).await?;
            parse_schema_v1_status(&body, ResetProvider::Codex, "didcodexreset.com")
                .map(|events| (events, "didcodexreset.com"))
        }
        ResetProvider::Antigravity => {
            let body = fetch_text(host, AGY_FALLBACK_URL, proxy).await?;
            parse_schema_v1_status(&body, ResetProvider::Antigravity, "agyreset.com")
                .map(|events| (events, "agyreset.com"))
        }
        ResetProvider::Claude => {
            let body = fetch_text(host, CLAUDE_FALLBACK_URL, proxy).await?;
            parse_claude_reset_status(&body).map(|events| (events, "claude-reset.com"))
        }
    }
}

async fn fetch_all(
    host: &Host,
    proxy: Option<&str>,
) -> Result<(Vec<OfficialResetEvent>, String), String> {
    let mut events = Vec::new();
    let mut sources: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    let fallback_providers = match fetch_text(host, ALLRESETS_URL, proxy)
        .await
        .and_then(|body| parse_allresets_status(&body))
    {
        Ok(primary) => {
            events.extend(primary.events);
            sources.push("allresets.com".to_owned());
            primary.stale_providers
        }
        Err(error) => {
            errors.push(format!("allresets.com: {error}"));
            vec![
                ResetProvider::Codex,
                ResetProvider::Antigravity,
                ResetProvider::Claude,
            ]
        }
    };
    for provider in fallback_providers {
        match fetch_fallback(host, provider, proxy).await {
            Ok((extra, source_name)) => {
                events.extend(extra);
                if !sources.iter().any(|existing| existing == source_name) {
                    sources.push(source_name.to_owned());
                }
            }
            Err(error) => {
                errors.push(format!("{}: {error}", provider.as_str()));
            }
        }
    }
    let merged = merge_and_dedup(events);
    if sources.is_empty() {
        return Err(errors.join("; "));
    }
    Ok((merged, sources.join(" + ")))
}

pub async fn read(
    host: Host,
    facts: Facts,
    options: Options,
    mut state: State,
) -> (State, Vec<OfficialResetEvent>) {
    let throttled = if options.manual {
        state.last_attempt_ms > 0 && options.now - state.last_attempt_ms < MANUAL_MIN_GAP_MS
    } else {
        state.next_allowed_ms > options.now
    };
    if throttled {
        return (state, Vec::new());
    }
    state.last_attempt_ms = options.now;
    let proxy = facts.proxy(&options.proxy_setting);
    match fetch_all(&host, proxy.as_deref()).await {
        Ok((events, source)) => {
            state.failures = 0;
            state.next_allowed_ms = options.now + options.interval_ms;
            let fresh = evaluate_fresh_events(&mut state, &events, options.now);
            state.snapshot = Snapshot {
                events,
                checked_at: Some(options.now),
                last_ok_at: Some(options.now),
                source: Some(source),
                error: None,
            };
            (state, fresh)
        }
        Err(error) => {
            state.failures = state.failures.saturating_add(1);
            let shift = state.failures.saturating_sub(1).min(5);
            let delay = (BASE_BACKOFF_MS << shift).min(MAX_BACKOFF_MS);
            state.next_allowed_ms = options.now + delay;
            state.snapshot.checked_at = Some(options.now);
            state.snapshot.error = Some(error);
            (state, Vec::new())
        }
    }
}

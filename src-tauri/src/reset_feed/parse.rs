use std::collections::HashMap;

use chrono::{DateTime, NaiveDate};
use serde_json::Value;

use super::types::{OfficialResetEvent, ResetConfidence, ResetEventKind, ResetProvider};

const CLAUDE_REDEEM_URL: &str = "https://clau.de/reset";
const CODEX_REDEEM_URL: &str = "https://chatgpt.com/codex/settings/usage";
const MAX_SUMMARY_CHARS: usize = 280;
const MAX_TITLE_CHARS: usize = 140;

#[derive(Debug, Default)]
pub(crate) struct AllResetsParsed {
    pub events: Vec<OfficialResetEvent>,
    pub stale_providers: Vec<ResetProvider>,
}

pub(crate) fn parse_timestamp_ms(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.timestamp_millis());
    }
    if let Ok(date) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        let dt = date.and_hms_opt(23, 59, 59)?;
        return Some(dt.and_utc().timestamp_millis());
    }
    None
}

pub(crate) fn extract_x_post_id(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !lower.contains("x.com/") && !lower.contains("twitter.com/") {
        return None;
    }
    let idx = lower.find("/status/")?;
    let rest = &trimmed[idx + "/status/".len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    (digits.len() >= 10).then_some(digits)
}

pub(crate) fn canonical_event_id(
    provider: ResetProvider,
    kind: ResetEventKind,
    source_url: Option<&str>,
    fallback_id: &str,
) -> String {
    let prefix = provider.as_str();
    let suffix = match kind {
        ResetEventKind::GlobalResetScheduled => ":scheduled",
        ResetEventKind::BankedResetGranted => ":banked",
        ResetEventKind::BankedResetExpiring => ":expiring",
        ResetEventKind::GlobalResetCompleted => "",
    };
    if let Some(post_id) = source_url.and_then(extract_x_post_id) {
        return format!("{prefix}:x:{post_id}{suffix}");
    }
    let clean: String = fallback_id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':'))
        .take(80)
        .collect();
    let key = if clean.is_empty() { "unknown" } else { clean.as_str() };
    format!("{prefix}:id:{key}{suffix}")
}

fn non_empty_str<'a>(value: &'a Value) -> Option<&'a str> {
    value.as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn truncate_text(raw: &str, max_chars: usize) -> String {
    let normalized = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = normalized.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

fn first_line(raw: &str, max_chars: usize) -> String {
    let line = raw
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    truncate_text(line, max_chars)
}

fn string_list(value: &Value) -> Vec<String> {
    match value {
        Value::Array(items) => items
            .iter()
            .filter_map(non_empty_str)
            .map(str::to_string)
            .collect(),
        Value::String(text) => text
            .split([',', '/'])
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

fn infer_redeem_url(provider: ResetProvider, kind: ResetEventKind, text: &str) -> Option<String> {
    if !matches!(kind, ResetEventKind::BankedResetGranted | ResetEventKind::BankedResetExpiring) {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if lower.contains("clau.de/reset") {
        return Some(CLAUDE_REDEEM_URL.to_string());
    }
    match provider {
        ResetProvider::Claude => Some(CLAUDE_REDEEM_URL.to_string()),
        ResetProvider::Codex => Some(CODEX_REDEEM_URL.to_string()),
        ResetProvider::Antigravity => None,
    }
}

fn parse_allresets_item(
    item: &Value,
    provider: ResetProvider,
    forced_kind: Option<ResetEventKind>,
) -> Option<OfficialResetEvent> {
    let announced_at = non_empty_str(&item["announced_at"]).and_then(parse_timestamp_ms)?;
    let reset_type = non_empty_str(&item["reset_type"]).unwrap_or_default().to_ascii_lowercase();
    let item_kind = non_empty_str(&item["kind"]).unwrap_or_default().to_ascii_lowercase();
    let kind = forced_kind.unwrap_or_else(|| {
        if item_kind == "credit" || reset_type == "banked" || reset_type == "credit" {
            ResetEventKind::BankedResetGranted
        } else if item_kind == "scheduled" || reset_type == "scheduled" {
            ResetEventKind::GlobalResetScheduled
        } else {
            ResetEventKind::GlobalResetCompleted
        }
    });
    let source_url = non_empty_str(&item["source_url"])
        .or_else(|| {
            item["sources"]
                .as_array()
                .and_then(|arr| arr.iter().find_map(|entry| non_empty_str(&entry["url"])))
        })
        .map(str::to_string);
    let source_author = non_empty_str(&item["source_author"])
        .or_else(|| {
            item["sources"]
                .as_array()
                .and_then(|arr| arr.iter().find_map(|entry| non_empty_str(&entry["handle"])))
        })
        .map(|handle| handle.trim_start_matches('@').to_string());
    let fallback_id = non_empty_str(&item["id"]).unwrap_or("latest");
    let text = non_empty_str(&item["text"]).unwrap_or_default();
    let note = non_empty_str(&item["note"]).unwrap_or_default();
    let summary_raw = non_empty_str(&item["summary"])
        .or_else(|| (!note.is_empty()).then_some(note))
        .or_else(|| (!text.is_empty()).then_some(text))
        .unwrap_or_default();
    let title_raw = non_empty_str(&item["title"])
        .or_else(|| (!text.is_empty()).then_some(text))
        .unwrap_or(summary_raw);
    let effective_at = non_empty_str(&item["effective_at"])
        .or_else(|| non_empty_str(&item["scheduled_for"]))
        .and_then(parse_timestamp_ms);
    let expires_at = non_empty_str(&item["expires_at"])
        .or_else(|| non_empty_str(&item["usable_until"]))
        .or_else(|| non_empty_str(&item["reset_offer"]["expires_on"]))
        .and_then(parse_timestamp_ms);
    let plans = {
        let direct = string_list(&item["plans"]);
        if direct.is_empty() {
            string_list(&item["audience"]["plans"])
        } else {
            direct
        }
    };
    let models = string_list(&item["models"]);
    let status = non_empty_str(&item["event_status"]).unwrap_or("confirmed");
    let confidence = if status.eq_ignore_ascii_case("provisional")
        || status.eq_ignore_ascii_case("unconfirmed")
    {
        ResetConfidence::Provisional
    } else {
        ResetConfidence::Confirmed
    };
    let redeem_url = infer_redeem_url(provider, kind, &format!("{title_raw} {summary_raw}"));
    Some(OfficialResetEvent {
        id: canonical_event_id(provider, kind, source_url.as_deref(), fallback_id),
        provider,
        kind,
        confidence,
        announced_at,
        effective_at,
        expires_at,
        plans,
        models,
        title: first_line(title_raw, MAX_TITLE_CHARS),
        summary: truncate_text(summary_raw, MAX_SUMMARY_CHARS),
        source_url,
        redeem_url,
        source_author,
        source_name: "allresets.com".to_string(),
        lead_minutes: None,
    })
}

pub(crate) fn parse_allresets_status(text: &str) -> Result<AllResetsParsed, String> {
    let root: Value = serde_json::from_str(text)
        .map_err(|error| format!("Invalid allresets JSON: {error}"))?;
    let providers = root["data"]["providers"]
        .as_object()
        .ok_or_else(|| "Missing data.providers in allresets payload".to_string())?;
    let mut parsed = AllResetsParsed::default();
    for (key, provider) in [
        ("codex", ResetProvider::Codex),
        ("antigravity", ResetProvider::Antigravity),
        ("claude", ResetProvider::Claude),
    ] {
        let Some(entry) = providers.get(key) else {
            parsed.stale_providers.push(provider);
            continue;
        };
        let upstream_ok = entry["upstream"]["ok"].as_bool().unwrap_or(true);
        let upstream_stale = entry["upstream"]["stale"].as_bool().unwrap_or(false);
        if !upstream_ok || upstream_stale {
            parsed.stale_providers.push(provider);
        }
        if let Some(event) = parse_allresets_item(&entry["latest_reset"], provider, None) {
            parsed.events.push(event);
        }
        if let Some(event) = parse_allresets_item(
            &entry["scheduled_reset"],
            provider,
            Some(ResetEventKind::GlobalResetScheduled),
        ) {
            parsed.events.push(event);
        }
        if let Some(offers) = entry["reset_offers"].as_array() {
            for offer in offers {
                if let Some(event) =
                    parse_allresets_item(offer, provider, Some(ResetEventKind::BankedResetGranted))
                {
                    parsed.events.push(event);
                }
            }
        }
    }
    parsed.events = merge_and_dedup(parsed.events);
    Ok(parsed)
}

pub(crate) fn parse_schema_v1_status(
    text: &str,
    provider: ResetProvider,
    source_name: &str,
) -> Result<Vec<OfficialResetEvent>, String> {
    let root: Value = serde_json::from_str(text)
        .map_err(|error| format!("Invalid {source_name} JSON: {error}"))?;
    let list = root["events"]
        .as_array()
        .ok_or_else(|| format!("Missing events array in {source_name} payload"))?;
    let mut out = Vec::new();
    for entry in list.iter().take(12) {
        let Some(announced_at) = non_empty_str(&entry["announcedAt"]).and_then(parse_timestamp_ms)
        else {
            continue;
        };
        let raw_kind = non_empty_str(&entry["kind"]).unwrap_or_default();
        let reset_type = non_empty_str(&entry["resetType"]).unwrap_or_default();
        let kind = if raw_kind.contains("scheduled") {
            ResetEventKind::GlobalResetScheduled
        } else if reset_type == "banked" {
            ResetEventKind::BankedResetGranted
        } else if raw_kind.contains("completed") || raw_kind.contains("confirmed") {
            ResetEventKind::GlobalResetCompleted
        } else {
            continue;
        };
        let source_url = non_empty_str(&entry["source"]["url"]).map(str::to_string);
        let source_author = non_empty_str(&entry["source"]["handle"])
            .or_else(|| non_empty_str(&entry["author"]["handle"]))
            .map(|handle| handle.trim_start_matches('@').to_string());
        let fallback_id = non_empty_str(&entry["source"]["postId"])
            .or_else(|| non_empty_str(&entry["signalId"]))
            .unwrap_or("event");
        let text_body = non_empty_str(&entry["text"])
            .or_else(|| non_empty_str(&entry["rationale"]))
            .unwrap_or_default();
        let rationale = non_empty_str(&entry["rationale"]).unwrap_or(text_body);
        let confidence_val = entry["confidence"].as_f64().unwrap_or(0.95);
        let schedule_basis = non_empty_str(&entry["scheduleBasis"]).unwrap_or_default();
        let confidence = if confidence_val < 0.75 || schedule_basis == "contextual_inference" {
            ResetConfidence::Provisional
        } else {
            ResetConfidence::Confirmed
        };
        let effective_at = non_empty_str(&entry["effectiveAt"]).and_then(parse_timestamp_ms);
        let expires_at = non_empty_str(&entry["expiresAt"]).and_then(parse_timestamp_ms);
        let plans = string_list(&entry["scope"]["plans"]);
        let mut models = string_list(&entry["scope"]["modelIds"]);
        if models.is_empty() {
            if let Some(scope_model) = non_empty_str(&entry["scope"]["modelScope"]) {
                models.push(scope_model.to_string());
            }
        }
        let redeem_url = infer_redeem_url(provider, kind, &format!("{text_body} {rationale}"));
        out.push(OfficialResetEvent {
            id: canonical_event_id(provider, kind, source_url.as_deref(), fallback_id),
            provider,
            kind,
            confidence,
            announced_at,
            effective_at,
            expires_at,
            plans,
            models,
            title: first_line(text_body, MAX_TITLE_CHARS),
            summary: truncate_text(rationale, MAX_SUMMARY_CHARS),
            source_url,
            redeem_url,
            source_author,
            source_name: source_name.to_string(),
            lead_minutes: None,
        });
    }
    Ok(merge_and_dedup(out))
}

pub(crate) fn parse_claude_reset_status(text: &str) -> Result<Vec<OfficialResetEvent>, String> {
    let root: Value = serde_json::from_str(text)
        .map_err(|error| format!("Invalid claude-reset.com JSON: {error}"))?;
    let data = root.get("data").unwrap_or(&root);
    let mut out = Vec::new();
    for (field, forced_kind) in [
        ("latest_reset", None),
        ("scheduled_reset", Some(ResetEventKind::GlobalResetScheduled)),
    ] {
        let Some(entry) = data.get(field).filter(|value| value.is_object()) else {
            continue;
        };
        let Some(announced_at) =
            non_empty_str(&entry["announced_at"]).and_then(parse_timestamp_ms)
        else {
            continue;
        };
        let reset_type = non_empty_str(&entry["reset_type"]).unwrap_or_default();
        let kind = forced_kind.unwrap_or_else(|| {
            if reset_type.eq_ignore_ascii_case("banked") {
                ResetEventKind::BankedResetGranted
            } else {
                ResetEventKind::GlobalResetCompleted
            }
        });
        let source_url = non_empty_str(&entry["source"]["url"]).map(str::to_string);
        let source_author = non_empty_str(&entry["source"]["author"])
            .map(|author| author.trim_start_matches('@').to_string());
        let fallback_id = non_empty_str(&entry["id"]).unwrap_or("claude-latest");
        let body = non_empty_str(&entry["text"]).unwrap_or_default();
        let verification = non_empty_str(&entry["verification"]).unwrap_or("curated");
        let confidence = if verification.eq_ignore_ascii_case("provisional") {
            ResetConfidence::Provisional
        } else {
            ResetConfidence::Confirmed
        };
        let expires_at = non_empty_str(&entry["usable_until"]).and_then(parse_timestamp_ms);
        let effective_at = non_empty_str(&entry["scheduled_for"]).and_then(parse_timestamp_ms);
        let plans = string_list(&entry["scope"]);
        let redeem_url = infer_redeem_url(ResetProvider::Claude, kind, body);
        out.push(OfficialResetEvent {
            id: canonical_event_id(ResetProvider::Claude, kind, source_url.as_deref(), fallback_id),
            provider: ResetProvider::Claude,
            kind,
            confidence,
            announced_at,
            effective_at,
            expires_at,
            plans,
            models: Vec::new(),
            title: first_line(body, MAX_TITLE_CHARS),
            summary: truncate_text(body, MAX_SUMMARY_CHARS),
            source_url,
            redeem_url,
            source_author,
            source_name: "claude-reset.com".to_string(),
            lead_minutes: None,
        });
    }
    Ok(merge_and_dedup(out))
}

fn prefer_event(existing: &OfficialResetEvent, candidate: &OfficialResetEvent) -> bool {
    let score = |event: &OfficialResetEvent| -> usize {
        let mut points = 0;
        if event.confidence == ResetConfidence::Confirmed {
            points += 4;
        }
        if event.expires_at.is_some() {
            points += 3;
        }
        if event.effective_at.is_some() {
            points += 3;
        }
        if event.redeem_url.is_some() {
            points += 2;
        }
        if !event.summary.is_empty() {
            points += 2;
        }
        if !event.plans.is_empty() {
            points += 1;
        }
        points
    };
    score(candidate) > score(existing)
}

pub(crate) fn merge_and_dedup(events: Vec<OfficialResetEvent>) -> Vec<OfficialResetEvent> {
    let mut map: HashMap<String, OfficialResetEvent> = HashMap::new();
    for event in events {
        match map.get(&event.id) {
            Some(existing) if !prefer_event(existing, &event) => {}
            _ => {
                map.insert(event.id.clone(), event);
            }
        }
    }
    let mut merged: Vec<OfficialResetEvent> = map.into_values().collect();
    merged.sort_by(|a, b| {
        b.announced_at
            .cmp(&a.announced_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    merged
}

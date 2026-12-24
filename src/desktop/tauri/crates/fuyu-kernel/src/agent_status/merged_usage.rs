use std::path::Path;

use super::{
    claude_desktop_usage, claude_statusline, magpie,
    sessions::parse_timestamp_ms,
    usage::{self, claude_dir, needs_fallback, newest, read_usage, UsageSource, UsageWindow},
};
use crate::claude_usage::{ClaudeUsage, UsageError};

pub type AgentUsage = usage::AgentUsage<UsageError>;

pub async fn claude_usage(home_dir: &Path, app_dir: Option<&Path>) -> Result<Option<AgentUsage>, String> {
    let magpie = magpie::read_usage(&claude_dir(home_dir))
        .await
        .map(usage::AgentUsage::into_typed);
    let (home, app) = (home_dir.to_path_buf(), app_dir.map(Path::to_path_buf));
    let local = match magpie {
        Some(magpie) => Some(magpie),
        None => tokio::task::spawn_blocking(move || read_local(&home, app.as_deref()))
            .await
            .map_err(|error| format!("Failed to join the usage task: {error}"))?,
    };
    let now_ms = unix_now_ms();
    let api = crate::claude_usage::fallback_usage(needs_fallback(local.as_ref(), now_ms)).await;
    let merged = merge(local, api);
    let now_ms = unix_now_ms();
    if merged.as_ref().is_some_and(|usage| usage.source == UsageSource::Magpie) || !needs_fallback(merged.as_ref(), now_ms) {
        return Ok(merged);
    }
    let home = home_dir.to_path_buf();
    let sample = tokio::task::spawn_blocking(move || {
        let organization = crate::claude_usage::signed_in_organization(&home);
        claude_desktop_usage::read(&home, organization.as_deref(), now_ms)
    })
    .await
    .map_err(|error| format!("Failed to join the desktop usage task: {error}"))?;
    Ok(claude_desktop_usage::fill_in(merged, sample, now_ms))
}

fn unix_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .unwrap_or_default()
}

pub fn read_local(home_dir: &Path, app_dir: Option<&Path>) -> Option<AgentUsage> {
    let cached = crate::claude_usage::cached_usage(home_dir).map(from_api);
    let statusline = app_dir
        .and_then(claude_statusline::read_usage)
        .map(usage::AgentUsage::into_typed);
    let hud = read_usage(home_dir).map(usage::AgentUsage::into_typed);
    newest(newest(statusline, hud), cached)
}

pub fn from_api(api: ClaudeUsage) -> AgentUsage {
    AgentUsage {
        updated_at: api.updated_at.and_then(|ms| i64::try_from(ms).ok()),
        five_hour: api_window(api.five_hour),
        seven_day: api_window(api.seven_day),
        models: Vec::new(),
        plan: None,
        source: UsageSource::Api,
        error: api.error,
        reset_credits: api.reset_credits,
    }
}

fn api_window(limit: Option<crate::claude_usage::UsageWindow>) -> Option<UsageWindow> {
    limit.map(|limit| UsageWindow {
        name: String::new(),
        used: limit.percent.clamp(0.0, 100.0),
        resets_at: limit.resets_at.as_deref().and_then(parse_timestamp_ms),
    })
}

pub fn merge(hud: Option<AgentUsage>, api: Option<ClaudeUsage>) -> Option<AgentUsage> {
    let Some(api) = api else { return hud };
    let api_at = api.updated_at.and_then(|ms| i64::try_from(ms).ok());
    let api_newer = api_at.is_some_and(|api_at| {
        hud.as_ref().is_none_or(|hud| hud.updated_at.is_none_or(|hud_at| api_at >= hud_at))
    });
    let mut usage = match hud {
        Some(hud) if api_newer => AgentUsage { models: Vec::new(), ..hud },
        Some(hud) => hud,
        None => AgentUsage {
            updated_at: None,
            five_hour: None,
            seven_day: None,
            models: Vec::new(),
            plan: None,
            source: UsageSource::Hud,
            error: None,
            reset_credits: Vec::new(),
        },
    };
    if api_newer {
        usage.updated_at = api_at;
        usage.five_hour = api_window(api.five_hour);
        usage.seven_day = api_window(api.seven_day);
        usage.source = UsageSource::Api;
    }
    if !api.reset_credits.is_empty() {
        usage.reset_credits = api.reset_credits;
    }
    usage.error = api.error;
    Some(usage)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{merge, usage::{self, parse_snapshot}, UsageSource};
    use crate::claude_usage::{ClaudeUsage, UsageError, UsageErrorKind, UsageWindow};

    #[test]
    fn direct_usage_replaces_an_older_hud_snapshot_and_keeps_its_error() {
        let parse_timestamp = super::super::sessions::parse_timestamp_ms;
        let hud_at = parse_timestamp("2026-11-06T12:00:00Z").unwrap();
        let hud = || {
            parse_snapshot(&json!({
                "updated_at": "2026-11-06T12:00:00Z",
                "five_hour": { "used_percentage": 27 },
                "model_scoped": [{ "display_name": "Fable", "utilization": 5 }],
                "balance_label": "Ultra 20x"
            }).to_string())
            .map(usage::AgentUsage::into_typed)
        };
        let api = |at: i64, error: Option<UsageErrorKind>| ClaudeUsage {
            five_hour: Some(UsageWindow { percent: 63.5, resets_at: Some("2026-11-06T15:00:00.123456+00:00".into()) }),
            seven_day: None,
            updated_at: Some(at as u64),
            error: error.map(|kind| UsageError { kind, message: "m".into() }),
            reset_credits: Vec::new(),
        };

        assert_eq!(merge(hud(), None), hud());
        assert_eq!(merge(None, None), None);

        let newer = merge(hud(), Some(api(hud_at + 1, None))).unwrap();
        assert_eq!(newer.source, UsageSource::Api);
        assert_eq!(newer.updated_at, Some(hud_at + 1));
        let five = newer.five_hour.as_ref().unwrap();
        assert_eq!((five.used, five.resets_at), (63.5, parse_timestamp("2026-11-06T15:00:00.123Z")));
        assert!(newer.models.is_empty());
        assert_eq!(newer.plan.as_deref(), Some("Ultra 20x"));

        let older = merge(hud(), Some(api(hud_at - 1, Some(UsageErrorKind::LoginRequired)))).unwrap();
        assert_eq!(older.source, UsageSource::Hud);
        assert_eq!(older.five_hour.map(|w| w.used), Some(27.0));
        assert_eq!(older.error.map(|e| e.kind), Some(UsageErrorKind::LoginRequired));

        let failed = merge(None, Some(ClaudeUsage { error: Some(UsageError { kind: UsageErrorKind::NoProxy, message: "m".into() }), ..ClaudeUsage::default() })).unwrap();
        assert_eq!((failed.five_hour, failed.seven_day, failed.source), (None, None, UsageSource::Hud));
        assert_eq!(failed.error.map(|e| e.kind), Some(UsageErrorKind::NoProxy));

        let shape = serde_json::to_value(merge(None, Some(api(7, Some(UsageErrorKind::NoProxy))))).unwrap();
        assert_eq!(shape["source"], "api");
        assert_eq!(shape["error"], json!({ "kind": "noProxy", "message": "m" }));
    }
}

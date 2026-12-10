use std::fs;

use super::{
    parse::{
        canonical_event_id, extract_x_post_id, merge_and_dedup, parse_allresets_status,
        parse_claude_reset_status, parse_schema_v1_status, parse_timestamp_ms,
    },
    state::{evaluate_fresh_events, load, save, PersistedState},
    types::{OfficialResetEvent, ResetConfidence, ResetEventKind, ResetProvider},
};

const ALLRESETS_SAMPLE: &str = r#"{
  "data": {
    "providers": {
      "codex": {
        "latest_reset": {
          "id": "2128395632465576043",
          "reset_type": "regular",
          "announced_at": "2026-12-03T07:47:17.000Z",
          "text": "My dot just confirmed that the reset is done",
          "source_url": "https://x.com/thsottiaux/status/2128395632465576043",
          "source_author": "thsottiaux"
        },
        "scheduled_reset": null,
        "reset_offers": [],
        "upstream": { "ok": true, "stale": false }
      },
      "antigravity": {
        "latest_reset": {
          "id": "2129336314948681895",
          "reset_type": "unspecified",
          "announced_at": "2026-12-05T22:05:13.000Z",
          "text": "Antigravity hit 5M weekly active users. Resetting Gemini quota for everyone!",
          "note": "Reset announced to celebrate reaching 5 million weekly active users.",
          "models": ["gemini"],
          "plans": ["all"],
          "source_url": "https://x.com/_mohansolo/status/2129336314948681895",
          "source_author": "_mohansolo"
        },
        "scheduled_reset": null,
        "reset_offers": [],
        "upstream": { "ok": true, "stale": true }
      },
      "claude": {
        "latest_reset": {
          "id": "2026-09-04-max-weekly",
          "reset_type": "weekly",
          "announced_at": "2026-09-04T20:08:45.000Z",
          "text": "Weekly limits reset for Max plans",
          "plans": ["max"],
          "source_url": "https://x.com/lydiahallie/status/2095967323412930677",
          "source_author": "lydiahallie"
        },
        "scheduled_reset": null,
        "reset_offers": [
          {
            "id": "2026-11-10-full-reset-pro-max-ultra-team",
            "kind": "credit",
            "event_status": "confirmed",
            "title": "One free full reset for Pro, Max, Ultra and Team",
            "summary": "Use it before Dec 10 from Settings > Usage or at clau.de/reset.",
            "announced_at": "2026-11-10T21:59:58Z",
            "reset_offer": { "expires_on": "2026-12-10" },
            "audience": { "plans": ["pro", "max", "ultra", "team"] },
            "sources": [
              {
                "url": "https://x.com/ClaudeDevs/status/2120275296637321476",
                "handle": "ClaudeDevs"
              }
            ]
          }
        ],
        "upstream": { "ok": true, "stale": false }
      }
    }
  }
}"#;

const AGYRESET_SCHEMA_V1_SAMPLE: &str = r#"{
  "schemaVersion": 1,
  "events": [
    {
      "signalId": "rs_21c971c7",
      "kind": "reset_completed",
      "resetType": "global",
      "announcedAt": "2026-12-05T22:05:13.000Z",
      "effectiveAt": null,
      "confidence": 0.99,
      "rationale": "Explicit global Gemini quota reset on Antigravity.",
      "scope": { "plans": ["all"], "modelScope": "gemini", "modelIds": [] },
      "source": {
        "handle": "_mohansolo",
        "postId": "2129336314948681895",
        "url": "https://x.com/_mohansolo/status/2129336314948681895"
      }
    }
  ]
}"#;

const CLAUDE_RESET_SAMPLE: &str = r#"{
  "data": {
    "latest_reset": {
      "id": "2120275296637321476",
      "kind": "reset",
      "reset_type": "banked",
      "scope": "Pro, Max, Ultra and Team",
      "announced_at": "2026-11-10T21:59:58.000Z",
      "usable_until": "2026-12-10T22:00:00.000Z",
      "text": "Free full reset available at http://clau.de/reset.",
      "verification": "curated",
      "source": {
        "author": "ClaudeDevs",
        "url": "https://x.com/ClaudeDevs/status/2120275296637321476"
      }
    }
  }
}"#;

fn sample_event(id: &str, provider: ResetProvider, kind: ResetEventKind, announced_at: i64) -> OfficialResetEvent {
    OfficialResetEvent {
        id: id.to_string(),
        provider,
        kind,
        confidence: ResetConfidence::Confirmed,
        announced_at,
        effective_at: None,
        expires_at: None,
        plans: vec!["all".to_string()],
        models: Vec::new(),
        title: "Reset announced".to_string(),
        summary: "Summary".to_string(),
        source_url: None,
        redeem_url: None,
        source_author: Some("thsottiaux".to_string()),
        source_name: "allresets.com".to_string(),
        lead_minutes: None,
    }
}

#[test]
fn extracts_x_post_id_and_builds_stable_canonical_id() {
    assert_eq!(
        extract_x_post_id("https://x.com/_mohansolo/status/2129336314948681895?s=20").as_deref(),
        Some("2129336314948681895")
    );
    assert_eq!(
        canonical_event_id(
            ResetProvider::Antigravity,
            ResetEventKind::GlobalResetCompleted,
            Some("https://x.com/_mohansolo/status/2129336314948681895"),
            "fallback"
        ),
        "antigravity:x:2129336314948681895"
    );
    assert_eq!(
        canonical_event_id(
            ResetProvider::Claude,
            ResetEventKind::BankedResetGranted,
            Some("https://x.com/ClaudeDevs/status/2120275296637321476"),
            "fallback"
        ),
        "claude:x:2120275296637321476:banked"
    );
}

#[test]
fn parses_allresets_and_detects_stale_provider_and_offers() {
    let parsed = parse_allresets_status(ALLRESETS_SAMPLE).unwrap();
    assert_eq!(parsed.stale_providers, vec![ResetProvider::Antigravity]);
    assert_eq!(parsed.events.len(), 4);
    let claude_offer = parsed
        .events
        .iter()
        .find(|event| event.kind == ResetEventKind::BankedResetGranted)
        .unwrap();
    assert_eq!(claude_offer.provider, ResetProvider::Claude);
    assert_eq!(claude_offer.redeem_url.as_deref(), Some("https://clau.de/reset"));
    assert!(claude_offer.expires_at.is_some());
    assert_eq!(claude_offer.plans, vec!["pro", "max", "ultra", "team"]);
}

#[test]
fn deduplicates_identical_post_across_primary_and_fallback_sources() {
    let primary = parse_allresets_status(ALLRESETS_SAMPLE).unwrap();
    let agy_fallback =
        parse_schema_v1_status(AGYRESET_SCHEMA_V1_SAMPLE, ResetProvider::Antigravity, "agyreset.com")
            .unwrap();
    let claude_fallback = parse_claude_reset_status(CLAUDE_RESET_SAMPLE).unwrap();

    let mut combined = primary.events;
    combined.extend(agy_fallback);
    combined.extend(claude_fallback);
    let deduped = merge_and_dedup(combined);

    let agy_count = deduped
        .iter()
        .filter(|event| event.id == "antigravity:x:2129336314948681895")
        .count();
    let claude_banked_count = deduped
        .iter()
        .filter(|event| event.id == "claude:x:2120275296637321476:banked")
        .count();
    assert_eq!(agy_count, 1);
    assert_eq!(claude_banked_count, 1);
}

#[test]
fn baseline_first_run_stays_silent_and_subsequent_new_event_fires_once() {
    let now = parse_timestamp_ms("2026-12-09T15:00:00Z").unwrap();
    let existing = sample_event(
        "codex:x:2128395632465576043",
        ResetProvider::Codex,
        ResetEventKind::GlobalResetCompleted,
        now - 3_600_000,
    );
    let mut persisted = PersistedState::default();

    let (fresh_first, initialized) = evaluate_fresh_events(&mut persisted, std::slice::from_ref(&existing), now);
    assert!(initialized);
    assert!(fresh_first.is_empty());

    let newer = sample_event(
        "antigravity:x:2130000000000000001",
        ResetProvider::Antigravity,
        ResetEventKind::GlobalResetCompleted,
        now - 60_000,
    );
    let (fresh_second, initialized_second) =
        evaluate_fresh_events(&mut persisted, &[newer.clone(), existing.clone()], now);
    assert!(!initialized_second);
    assert_eq!(fresh_second.len(), 1);
    assert_eq!(fresh_second[0].id, newer.id);

    let (fresh_third, _) = evaluate_fresh_events(&mut persisted, &[newer, existing], now);
    assert!(fresh_third.is_empty());
}

#[test]
fn ignores_stale_historical_event_and_fires_scheduled_and_expiring_reminders_once() {
    let now = parse_timestamp_ms("2026-12-09T15:00:00Z").unwrap();
    let mut persisted = PersistedState {
        initialized: true,
        ..PersistedState::default()
    };

    let ancient = sample_event(
        "claude:x:2000000000000000000",
        ResetProvider::Claude,
        ResetEventKind::GlobalResetCompleted,
        now - 20 * 24 * 3600 * 1000,
    );
    let mut scheduled = sample_event(
        "codex:x:2130000000000000010:scheduled",
        ResetProvider::Codex,
        ResetEventKind::GlobalResetScheduled,
        now - 5 * 60 * 1000,
    );
    scheduled.effective_at = Some(now + 20 * 60 * 1000);
    persisted.seen_ids.push(scheduled.id.clone());

    let mut offer = sample_event(
        "claude:x:2120275296637321476:banked",
        ResetProvider::Claude,
        ResetEventKind::BankedResetGranted,
        now - 28 * 24 * 3600 * 1000,
    );
    offer.expires_at = Some(now + 20 * 3600 * 1000);
    persisted.seen_ids.push(offer.id.clone());

    let (fresh, _) = evaluate_fresh_events(&mut persisted, &[ancient, scheduled.clone(), offer.clone()], now);
    assert_eq!(fresh.len(), 2);
    assert!(fresh
        .iter()
        .any(|event| event.kind == ResetEventKind::GlobalResetScheduled && event.lead_minutes == Some(30)));
    assert!(fresh
        .iter()
        .any(|event| event.kind == ResetEventKind::BankedResetExpiring && event.lead_minutes == Some(24 * 60)));

    let (repeat, _) = evaluate_fresh_events(&mut persisted, &[scheduled, offer], now + 60_000);
    assert!(repeat.is_empty());
}

#[test]
fn persists_and_reloads_state_atomically() {
    let dir = std::env::temp_dir().join(format!("fuyu-reset-feed-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let state = PersistedState {
        initialized: true,
        seen_ids: vec!["codex:x:2128395632465576043".to_string()],
        fired_reminders: vec!["upcoming:codex:x:1:30".to_string()],
        snapshot: Default::default(),
    };
    save(&dir, &state).unwrap();
    let loaded = load(&dir);
    assert_eq!(loaded, state);
    let _ = fs::remove_dir_all(&dir);
}

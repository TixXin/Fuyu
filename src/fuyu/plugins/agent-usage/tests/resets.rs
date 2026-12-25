mod support;

use agent_usage::alerts::{WindowSub, confirm_window_reset, take_due_window_subs};
use agent_usage::reset_feed::{
    OfficialResetEvent, ResetConfidence, ResetEventKind, ResetProvider, State as FeedState,
    evaluate_fresh_events, is_safe_https_url, merge_and_dedup, parse_allresets_status,
    parse_claude_reset_status, parse_schema_v1_status,
};
use fuyu_contracts_ai::usage::{Source, Usage, Window};
use fuyu_plugin::api::Point;
use fuyu_system_base::timer::{Due, TimerV1};
use serde_json::json;
use support::{NOW, Stage, World};

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;

fn only_claude() -> Stage {
    Stage::new().set("codex", false).set("antigravity", false)
}

#[test]
fn window_reset_bell_subscribes_persists_and_alerts_confirmed_or_estimated() {
    let mut world = only_claude()
        .hud(82.0, 40.0, "2027-01-15T07:59:00Z")
        .start();

    world
        .fake
        .pick(&World::page(), "订阅重置提醒", "Claude · 5 小时（3 小时后）");
    assert_eq!(world.fake.plugin().window_subs().len(), 1);
    assert!(world.stage.timer.set_ids().contains(&"window-sub".to_owned()));

    let saved = world.fake.stop();
    let mut restarted = only_claude()
        .hud(82.0, 40.0, "2027-01-15T07:59:00Z")
        .state(saved)
        .start();
    assert_eq!(restarted.fake.plugin().window_subs().len(), 1);
    assert!(restarted.stage.timer.set_ids().contains(&"window-sub".to_owned()));

    restarted.fake.pass(2 * HOUR + 30 * MINUTE + 16_000);
    let at = i64::try_from(restarted.fake.now()).expect("time");
    restarted.fake.emit(
        TimerV1::due(),
        &Due {
            id: "window-sub".to_owned(),
            seq: 1,
            due_ms: at,
            fired_ms: at,
            missed: false,
        },
    );
    let banner = restarted.banner().expect("estimated reset banner");
    assert_eq!(banner.title, "Claude 5 小时已到预计重置时间");
    assert!(restarted.fake.plugin().window_subs().is_empty());

    let sub = WindowSub {
        agent: "claudeCode".to_owned(),
        window: "fiveHour".to_owned(),
        resets_at_ms: NOW + 60_000,
        created_at_ms: NOW,
    };
    let fresh = Usage {
        updated_ms: Some(NOW + 75_000),
        five_hour: Some(Window {
            name: String::new(),
            used: 0.0,
            resets_at_ms: Some(NOW + 5 * 3_600_000),
        }),
        source: Source::Hud,
        ..Usage::default()
    };
    assert!(confirm_window_reset(&sub, Some(&fresh), NOW + 80_000));
    let (due, left) = take_due_window_subs(std::slice::from_ref(&sub), NOW + 60_000 + 25 * 3_600_000);
    assert!(due.is_empty() && left.is_empty());
}

#[test]
fn official_reset_feed_dedups_silences_baseline_and_fires_preview_and_expiry_once() {
    let allresets = json!({
        "data": {
            "providers": {
                "claude": {
                    "upstream": { "ok": true, "stale": false },
                    "latest_reset": {
                        "id": "c-1",
                        "announced_at": "2027-01-15T07:00:00Z",
                        "source_url": "https://x.com/claudeai/status/1234567890123",
                        "text": "Global reset completed"
                    }
                },
                "codex": {
                    "upstream": { "ok": false, "stale": true }
                },
                "antigravity": {
                    "upstream": { "ok": true, "stale": false }
                }
            }
        }
    });
    let parsed = parse_allresets_status(&allresets.to_string()).expect("allresets");
    assert_eq!(parsed.events.len(), 1);
    assert_eq!(parsed.stale_providers, vec![ResetProvider::Codex]);

    let claude_fallback = json!({
        "data": {
            "latest_reset": {
                "id": "c-other",
                "announced_at": "2027-01-15T07:00:00Z",
                "source": { "url": "https://twitter.com/claudeai/status/1234567890123" },
                "text": "Same post with richer summary",
                "verification": "provisional"
            }
        }
    });
    let extra = parse_claude_reset_status(&claude_fallback.to_string()).expect("fallback");
    let merged = merge_and_dedup([parsed.events, extra].concat());
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].confidence, ResetConfidence::Confirmed);

    let codex_v1 = json!({
        "events": [{
            "announcedAt": "2027-01-15T07:30:00Z",
            "kind": "global_reset_scheduled",
            "effectiveAt": "2027-01-15T08:50:00Z",
            "confidence": 0.6,
            "text": "Scheduled Codex reset",
            "source": { "postId": "p-sched", "url": "https://x.com/openai/status/9876543210987" }
        }]
    });
    let sched = parse_schema_v1_status(&codex_v1.to_string(), ResetProvider::Codex, "didcodexreset.com")
        .expect("v1");
    assert_eq!(sched[0].confidence, ResetConfidence::Provisional);

    let mut feed = FeedState::default();
    assert!(evaluate_fresh_events(&mut feed, &merged, NOW).is_empty());
    assert!(feed.initialized);

    let first_sched = evaluate_fresh_events(&mut feed, &sched, NOW);
    assert_eq!(first_sched.len(), 2);
    assert!(first_sched.iter().any(|ev| ev.lead_minutes == Some(60)));
    assert!(evaluate_fresh_events(&mut feed, &sched, NOW + 60_000).is_empty());
    let at_30 = evaluate_fresh_events(&mut feed, &sched, NOW + 25 * 60_000);
    assert_eq!(at_30.len(), 1);
    assert_eq!(at_30[0].lead_minutes, Some(30));

    let banked = OfficialResetEvent {
        id: "claude:id:offer1:banked".to_owned(),
        provider: ResetProvider::Claude,
        kind: ResetEventKind::BankedResetGranted,
        confidence: ResetConfidence::Confirmed,
        announced_at: NOW,
        effective_at: None,
        expires_at: Some(NOW + 20 * 3_600_000),
        plans: vec![],
        models: vec![],
        title: "Free reset".to_owned(),
        summary: "Claim at clau.de/reset".to_owned(),
        source_url: Some("https://clau.de/reset".to_owned()),
        redeem_url: Some("https://clau.de/reset".to_owned()),
        source_author: None,
        source_name: "allresets.com".to_owned(),
        lead_minutes: None,
    };
    let banked_alerts = evaluate_fresh_events(&mut feed, std::slice::from_ref(&banked), NOW);
    assert!(banked_alerts.iter().any(|ev| ev.kind == ResetEventKind::BankedResetGranted));
    assert!(banked_alerts.iter().any(|ev| ev.kind == ResetEventKind::BankedResetExpiring && ev.lead_minutes == Some(24 * 60)));
    assert!(evaluate_fresh_events(&mut feed, &[banked], NOW + 60_000).is_empty());
}

#[test]
fn official_reset_feed_only_opens_safe_https_urls_and_handles_backoff() {
    assert!(is_safe_https_url("https://clau.de/reset"));
    for bad in [
        "http://clau.de/reset",
        "javascript:alert(1)",
        "https://user@clau.de/reset",
        "https://clau.de/reset bad",
    ] {
        assert!(!is_safe_https_url(bad), "{bad}");
    }

    let initial = json!({
        "data": {
            "providers": {
                "claude": { "upstream": { "ok": true, "stale": false } },
                "codex": { "upstream": { "ok": true, "stale": false } },
                "antigravity": { "upstream": { "ok": true, "stale": false } }
            }
        }
    });
    let mut world = only_claude()
        .set("officialReset", true)
        .set("askWhenStale", false)
        .answer("allresets.com/api/v1/status", 200, &initial.to_string())
        .start();
    assert!(world.banner().is_none());

    let next = json!({
        "data": {
            "providers": {
                "claude": {
                    "upstream": { "ok": true, "stale": false },
                    "latest_reset": {
                        "id": "new-1",
                        "announced_at": "2027-01-15T08:15:00Z",
                        "event_status": "provisional",
                        "source_url": "https://x.com/claudeai/status/1111111111111",
                        "text": "Everyone got a reset"
                    }
                },
                "codex": { "upstream": { "ok": true, "stale": false } },
                "antigravity": { "upstream": { "ok": true, "stale": false } }
            }
        }
    });
    world
        .stage
        .net
        .route("allresets.com/api/v1/status", 200, &next.to_string());
    world.later(15 * MINUTE);

    let banner = world.banner().expect("official reset banner");
    assert_eq!(banner.title, "疑似：Claude 官网已全员重置额度");
    world.fake.click(&fuyu_plugin::Surface::new(Point::Banner, "alert"), "查看公告");
    assert_eq!(
        world.stage.shell.opened(),
        ["https://x.com/claudeai/status/1111111111111"]
    );
    assert!(world.shows("官网重置动态") && world.shows("Everyone got a reset"), "{:?}", world.texts());

    world.click("刷新");
    assert!(world.shows("60 秒后能再查"), "{:?}", world.texts());
}

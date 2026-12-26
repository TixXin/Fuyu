use local_api::activities::{
    ActivityStore, LINGER_MS, MAX_ACTIVITIES, MAX_QUEUED_PRESSES, MAX_UPDATES_PER_WINDOW,
    MAX_WAITERS, STALE_MS, parse_patch,
};
use local_api::ask::{AskKind, AskSettlement, AskStore, MAX_QUEUED, parse_question};
use local_api::clipboard_api::ClipboardAction;
use serde_json::json;

const T0: u64 = 1_800_000_000_000;

#[test]
fn activity_validation_source_lock_and_limits_match_legacy_rules() {
    for bad in [
        json!({ "source": "ci", "title": "Build", "unknown": true }),
        json!({ "source": "BAD", "title": "Build" }),
        json!({ "source": "ci", "title": "" }),
        json!({ "source": "ci", "title": "Build", "progress": 1.2 }),
        json!({ "source": "ci", "title": "Build", "state": "paused" }),
        json!({ "source": "ci", "title": "Build", "icon": "sparkles" }),
        json!({
            "source": "ci",
            "title": "Build",
            "buttons": [
                { "id": "a", "label": "A" },
                { "id": "a", "label": "Dup" }
            ]
        }),
        json!({
            "source": "ci",
            "title": "Build",
            "buttons": [
                { "id": "b1", "label": "1" },
                { "id": "b2", "label": "2" },
                { "id": "b3", "label": "3" },
                { "id": "b4", "label": "4" }
            ]
        }),
    ] {
        assert_eq!(parse_patch(&bad).unwrap_err().status, 400, "{bad}");
    }

    let mut store = ActivityStore::default();
    let patch = parse_patch(&json!({
        "source": "ci",
        "name": "Pipeline",
        "title": "Building",
        "progress": 0.25,
        "buttons": [{ "id": "cancel", "label": "Cancel" }],
    }))
    .unwrap();
    let (created_act, created) = store.put("job-1", patch, T0).expect("created");
    assert!(created);
    assert_eq!(created_act.name, "Pipeline");

    let hijack = parse_patch(&json!({ "source": "other-source", "title": "Steal" })).unwrap();
    assert_eq!(store.put("job-1", hijack, T0 + 10).unwrap_err().status, 409);

    for idx in 1..MAX_ACTIVITIES {
        let p = parse_patch(&json!({ "source": "ci", "title": format!("Job {idx}") })).unwrap();
        assert!(store.put(&format!("job-{}", idx + 1), p, T0 + idx as u64).is_ok());
    }
    let overflow = parse_patch(&json!({ "source": "ci", "title": "Too many" })).unwrap();
    assert_eq!(store.put("job-overflow", overflow, T0 + 100).unwrap_err().status, 429);

    let mut rate_store = ActivityStore::default();
    for step in 0..MAX_UPDATES_PER_WINDOW {
        let p = parse_patch(&json!({ "source": "fast", "title": "Tick" })).unwrap();
        assert!(rate_store.put("job", p, T0 + step as u64).is_ok());
    }
    let extra = parse_patch(&json!({ "source": "fast", "title": "Blocked" })).unwrap();
    assert_eq!(rate_store.put("job", extra, T0 + 500).unwrap_err().status, 429);
    let other_source = parse_patch(&json!({ "source": "other", "title": "Allowed" })).unwrap();
    assert!(rate_store.put("other-job", other_source, T0 + 500).is_ok());
}

#[test]
fn activity_waiters_give_clicks_only_to_latest_waiter_and_queue_unclaimed_presses() {
    let mut store = ActivityStore::default();
    let patch = parse_patch(&json!({
        "source": "ci",
        "title": "Deploy",
        "buttons": [
            { "id": "pause", "label": "Pause" },
            { "id": "retry", "label": "Retry" },
            { "id": "abort", "label": "Abort" }
        ],
    }))
    .unwrap();
    store.put("deploy", patch, T0).unwrap();

    for idx in 0..(MAX_QUEUED_PRESSES + 2) {
        let btn = if idx < 2 { "abort" } else { "pause" };
        store.press("deploy", btn).unwrap();
    }
    let immediate = store.begin_wait(1, "deploy", 30, T0).unwrap();
    assert_eq!(immediate, Some(json!({ "event": "pressed", "button": "pause" })));
    for req_id in 2..=(MAX_QUEUED_PRESSES as u64) {
        assert_eq!(
            store.begin_wait(req_id, "deploy", 30, T0).unwrap(),
            Some(json!({ "event": "pressed", "button": "pause" }))
        );
    }

    assert_eq!(store.begin_wait(101, "deploy", 60, T0).unwrap(), None);
    assert_eq!(store.begin_wait(102, "deploy", 60, T0).unwrap(), None);
    assert_eq!(store.waiter_count(), 2);

    store.press("deploy", "pause").unwrap();
    let ready = store.drain_ready(T0 + 100);
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].request_id, 102);
    assert_eq!(ready[0].body, json!({ "event": "pressed", "button": "pause" }));
    assert_eq!(store.waiter_count(), 1);

    store.press("deploy", "retry").unwrap();
    assert!(
        store.drain_ready(T0 + 200).is_empty(),
        "superseded waiter 101 must not consume second press meant for next waiter"
    );

    let next_waiter = store.begin_wait(103, "deploy", 60, T0 + 300).unwrap();
    assert_eq!(next_waiter, Some(json!({ "event": "pressed", "button": "retry" })));

    let finish = parse_patch(&json!({ "state": "success" })).unwrap();
    store.put("deploy", finish, T0 + 400).unwrap();
    let ended = store.drain_ready(T0 + 400);
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].request_id, 101);
    assert_eq!(ended[0].body, json!({ "event": "ended", "state": "success" }));

    assert!(!store.expire(T0 + 400 + LINGER_MS - 1));
    assert!(store.expire(T0 + 400 + LINGER_MS));
    assert!(store.list().is_empty());
}

#[test]
fn activity_waiter_cap_timeout_stale_expiry_and_client_disconnect_work() {
    let mut store = ActivityStore::default();
    let patch = parse_patch(&json!({ "source": "ci", "title": "Long job" })).unwrap();
    store.put("long", patch, T0).unwrap();

    for idx in 0..MAX_WAITERS {
        assert_eq!(
            store.begin_wait(1_000 + idx as u64, "long", 10, T0).unwrap(),
            None
        );
    }
    assert_eq!(
        store.begin_wait(9_999, "long", 10, T0).unwrap_err().status,
        429
    );

    assert!(store.gone(1_000));
    assert_eq!(store.begin_wait(2_000, "long", 5, T0).unwrap(), None);

    let timed_out = store.drain_ready(T0 + 5_000);
    assert_eq!(timed_out.len(), 1);
    assert_eq!(timed_out[0].request_id, 2_000);
    assert_eq!(timed_out[0].body, json!({ "event": "timeout", "state": "running" }));

    assert!(store.expire(T0 + STALE_MS));
    let remaining = store.drain_ready(T0 + STALE_MS);
    assert_eq!(remaining.len(), MAX_WAITERS - 1);
    assert!(remaining.iter().all(|res| res.body["event"] == "ended"));
}

#[test]
fn ask_queue_validates_options_replies_decline_timeout_and_never_auto_allows_clipboard() {
    for bad in [
        json!({ "source": "ci", "title": "Q?", "extra": 1 }),
        json!({ "source": "ci", "title": "" }),
        json!({ "source": "ci", "title": "Q?", "options": [{ "id": "only", "label": "One" }] }),
        json!({
            "source": "ci",
            "title": "Q?",
            "options": [
                { "id": "dup", "label": "A" },
                { "id": "dup", "label": "B" }
            ]
        }),
        json!({ "source": "ci", "title": "Q?", "timeoutSeconds": 601 }),
    ] {
        assert_eq!(parse_question(&bad).unwrap_err().status, 400, "{bad}");
    }

    let mut store = AskStore::default();
    for idx in 0..MAX_QUEUED {
        let q = parse_question(&json!({
            "source": "ci",
            "title": format!("Question {idx}?"),
            "allowText": idx == 0,
            "timeoutSeconds": 30,
        }))
        .unwrap();
        store
            .push(500 + idx as u64, q, AskKind::UserQuestion, T0)
            .unwrap();
    }
    let overflow = parse_question(&json!({ "source": "ci", "title": "9th?" })).unwrap();
    assert_eq!(
        store
            .push(599, overflow, AskKind::UserQuestion, T0)
            .unwrap_err()
            .status,
        429
    );

    assert!(store.answer(1, Some("invalid_opt"), None).is_err());
    assert!(store.answer(1, None, Some(&"x".repeat(2_001))).is_err());
    assert!(store.answer(2, None, Some("not allowed")).is_err());

    let answered = store.answer(1, Some("yes"), Some("  ship it  ")).unwrap();
    assert_eq!(
        answered,
        AskSettlement::Respond {
            request_id: 500,
            outcome: Ok(json!({ "status": "answered", "option": "yes", "text": "ship it" })),
        }
    );

    let declined = store.decline(2).unwrap();
    match declined {
        AskSettlement::Respond {
            request_id: 501,
            outcome: Err(err),
        } => assert_eq!(err.status, 403),
        other => panic!("unexpected decline outcome: {other:?}"),
    }

    let dismissed = store.dismiss(3).unwrap();
    assert_eq!(
        dismissed,
        AskSettlement::Respond {
            request_id: 502,
            outcome: Ok(json!({ "status": "unanswered" })),
        }
    );

    assert!(store.gone(503));

    let expired = store.expire(T0 + 30_000);
    assert_eq!(expired.len(), 4);
    for item in expired {
        match item {
            AskSettlement::Respond { outcome: Ok(val), .. } => {
                assert_eq!(val, json!({ "status": "unanswered" }));
            }
            other => panic!("unexpected expired outcome: {other:?}"),
        }
    }

    let clip_q = parse_question(&json!({
        "source": "agent",
        "title": "Allow copy?",
        "options": [
            { "id": "allow", "label": "Allow" },
            { "id": "deny", "label": "Don't allow" }
        ],
        "timeoutSeconds": 120,
    }))
    .unwrap();
    let clip_ask = store
        .push(
            701,
            clip_q.clone(),
            AskKind::Clipboard {
                entry_id: "e1".into(),
                action: ClipboardAction::Copy,
            },
            T0,
        )
        .unwrap();
    let denied = store.answer(clip_ask.id, Some("deny"), None).unwrap();
    assert_eq!(
        denied,
        AskSettlement::Respond {
            request_id: 701,
            outcome: Ok(json!({ "status": "denied", "changed": false })),
        }
    );

    let clip_ask_timeout = store
        .push(
            702,
            clip_q,
            AskKind::Clipboard {
                entry_id: "e2".into(),
                action: ClipboardAction::Delete,
            },
            T0,
        )
        .unwrap();
    assert_eq!(clip_ask_timeout.id, clip_ask.id + 1);
    let timed_out_clip = store.expire(T0 + 120_000);
    assert_eq!(
        timed_out_clip,
        vec![AskSettlement::Respond {
            request_id: 702,
            outcome: Ok(json!({ "status": "unanswered", "changed": false })),
        }]
    );
}

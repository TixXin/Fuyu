use std::collections::BTreeSet;

use fuyu_plugin::Plugin;
use fuyu_plugin::fake::assert_texts;
use fuyu_plugin::parse_texts;
use fuyu_system_base::{Bytes, Content};
use local_api::LocalApi;
use local_api::config::{
    ConfigPaths, PREFERRED_PORT, generate_token, is_valid_token, normalize_loaded, parse_config,
};
use local_api::external_agents::{ExternalAgentsStore, parse_report};
use local_api::notify::{MAX_PER_WINDOW, MAX_SOURCES, Senders, WINDOW_MS, parse as parse_notice};
use local_api::routes::{
    MAX_BODY_BYTES, RequestHeaders, check_access, check_mounted_request, extract_body, route,
};
use local_api::switches::{
    AGENTS_PLUGIN, CLIPBOARD_PLUGIN, FeatureRoster, MESSAGES_PLUGIN, NOTES_PLUGIN, TODOS_PLUGIN,
    check_with,
};
use serde_json::{Value, json};

const VALID_TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const T0: u64 = 1_800_000_000_000;

#[test]
fn bilingual_texts_match_and_english_contains_no_han_characters() {
    assert_texts(LocalApi::TEXT);
    let en = parse_texts(LocalApi::TEXT.en).expect("en.toml");
    for (key, value) in &en {
        assert!(
            !value.chars().any(|ch| ('\u{4E00}'..='\u{9FFF}').contains(&ch)),
            "en.toml key {key} contains Chinese characters: {value}"
        );
    }
}

#[test]
fn token_generation_and_config_normalization_reject_bom_and_invalid_tokens() {
    let generated = generate_token().expect("token");
    assert!(is_valid_token(&generated));
    assert!(!is_valid_token(""));
    assert!(!is_valid_token("test-token"));
    assert!(!is_valid_token(&"g".repeat(64)));

    assert!(parse_config("\u{feff}{\"port\":39271}").is_none());
    let (cfg, changed) = normalize_loaded(Some("not-json"), 41_000, VALID_TOKEN).expect("normalized");
    assert!(changed);
    assert_eq!(cfg.port, 41_000);
    assert!(is_valid_token(&cfg.token));
    assert_ne!(cfg.token, VALID_TOKEN);

    let (adopted, changed_missing) = normalize_loaded(None, 42_000, VALID_TOKEN).expect("missing");
    assert!(!changed_missing);
    assert_eq!(adopted.port, 42_000);
    assert_eq!(adopted.token, VALID_TOKEN);

    let at = |data: &str| {
        ConfigPaths::from_known(&fuyu_system_data::fs::KnownDirs {
            home: Some("C:\\Users\\alice".into()),
            config: Some("C:\\Users\\alice\\AppData\\Roaming".into()),
            data: Some(data.into()),
            ..Default::default()
        })
        .primary
    };
    assert_eq!(
        at("D:\\apps\\portable\\engine\\data\\@fuyu\\local-api"),
        "D:/apps/portable/local-api.json"
    );
    assert_eq!(
        at("C:\\Users\\alice\\AppData\\Roaming\\com.tixxin.fuyu\\engine\\data\\@fuyu\\local-api"),
        "C:/Users/alice/AppData/Roaming/com.tixxin.fuyu/local-api.json"
    );
    assert_eq!(at("D:/somewhere/else"), "");
    assert_eq!(at("/engine/data/@fuyu/local-api"), "");
}

#[test]
fn access_gate_checks_origin_host_and_constant_time_bearer_token() {
    let ok = RequestHeaders::from_pairs(&[
        ("Host".into(), "127.0.0.1:39271".into()),
        ("Authorization".into(), format!("Bearer {VALID_TOKEN}")),
    ]);
    assert_eq!(check_access(&ok, VALID_TOKEN, PREFERRED_PORT), Ok(()));
    assert_eq!(check_mounted_request(&ok, VALID_TOKEN, PREFERRED_PORT), Ok(()));

    let localhost = RequestHeaders::from_pairs(&[
        ("host".into(), "localhost:39271".into()),
        ("authorization".into(), format!("bearer {VALID_TOKEN}")),
    ]);
    assert_eq!(check_access(&localhost, VALID_TOKEN, PREFERRED_PORT), Ok(()));

    let empty_token_attempt = RequestHeaders::from_pairs(&[
        ("Host".into(), "127.0.0.1:39271".into()),
        ("Authorization".into(), "Bearer ".into()),
    ]);
    assert_eq!(check_access(&empty_token_attempt, "", PREFERRED_PORT).unwrap_err().status, 401);
    assert_eq!(
        check_mounted_request(&RequestHeaders::default(), "", PREFERRED_PORT)
            .unwrap_err()
            .status,
        401
    );

    let with_origin = RequestHeaders::from_pairs(&[
        ("Host".into(), "127.0.0.1:39271".into()),
        ("Origin".into(), "https://evil.example".into()),
        ("Authorization".into(), format!("Bearer {VALID_TOKEN}")),
    ]);
    assert_eq!(check_access(&with_origin, VALID_TOKEN, PREFERRED_PORT).unwrap_err().status, 403);
    assert_eq!(
        check_mounted_request(&with_origin, VALID_TOKEN, PREFERRED_PORT)
            .unwrap_err()
            .status,
        403
    );

    for bad_host in ["127.0.0.1:9999", "example.com:39271", "0.0.0.0:39271"] {
        let headers = RequestHeaders::from_pairs(&[
            ("Host".into(), bad_host.into()),
            ("Authorization".into(), format!("Bearer {VALID_TOKEN}")),
        ]);
        assert_eq!(check_access(&headers, VALID_TOKEN, PREFERRED_PORT).unwrap_err().status, 403);
        assert_eq!(
            check_mounted_request(&headers, VALID_TOKEN, PREFERRED_PORT)
                .unwrap_err()
                .status,
            403
        );
    }

    let dup_host = RequestHeaders::from_pairs(&[
        ("Host".into(), "127.0.0.1:39271".into()),
        ("Host".into(), "localhost:39271".into()),
        ("Authorization".into(), format!("Bearer {VALID_TOKEN}")),
    ]);
    assert_eq!(check_access(&dup_host, VALID_TOKEN, PREFERRED_PORT).unwrap_err().status, 403);

    let wrong_token = RequestHeaders::from_pairs(&[
        ("Host".into(), "127.0.0.1:39271".into()),
        (
            "Authorization".into(),
            "Bearer ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff".into(),
        ),
    ]);
    assert_eq!(check_access(&wrong_token, VALID_TOKEN, PREFERRED_PORT).unwrap_err().status, 401);
    assert_eq!(
        check_mounted_request(&wrong_token, VALID_TOKEN, PREFERRED_PORT)
            .unwrap_err()
            .status,
        401
    );
}

#[test]
fn route_table_maps_every_endpoint_decodes_plus_in_queries_and_enforces_limits() {
    assert_eq!(route("GET", "/v1/health", b"").unwrap().method, "health");

    let todos_query = route(
        "GET",
        "/v1/todos?date=2027-01-15&source=my+ci&externalId=build%2B%2B#ignored",
        b"",
    )
    .expect("todos.list");
    assert_eq!(todos_query.method, "todos.list");
    assert!(!todos_query.writes);
    assert_eq!(
        todos_query.params,
        json!({
            "date": "2027-01-15",
            "source": "my ci",
            "externalId": "build++",
        })
    );

    assert_eq!(
        route("GET", "/v1/todos/days?from=2027-01-01&to=2027-01-07", b"")
            .unwrap()
            .params,
        json!({ "from": "2027-01-01", "to": "2027-01-07" })
    );
    assert_eq!(
        route("GET", "/v1/todos/item_1.a-2", b"").unwrap().params,
        json!({ "id": "item_1.a-2" })
    );
    assert_eq!(route("GET", "/v1/todos/bad id", b"").unwrap_err().status, 404);

    let added = route("POST", "/v1/todos", br#"{"title":"Ship"}"#).unwrap();
    assert!(added.writes);
    assert_eq!(added.method, "todos.add");

    let updated = route("PATCH", "/v1/todos/t-1", br#"{"completed":true}"#).unwrap();
    assert!(updated.writes);
    assert_eq!(updated.params, json!({ "id": "t-1", "completed": true }));

    let deleted = route("DELETE", "/v1/todos/t-1", b"").unwrap();
    assert!(deleted.writes);
    assert_eq!(deleted.method, "todos.remove");

    assert_eq!(route("GET", "/v1/note?date=2027-01-15", b"").unwrap().method, "note.get");
    assert!(route("PUT", "/v1/note", br#"{"append":"hello"}"#).unwrap().writes);

    assert_eq!(
        route("GET", "/v1/clipboard?limit=35", b"").unwrap().params,
        json!({ "limit": 35 })
    );
    let clip_change = route("POST", "/v1/clipboard/c9", br#"{"action":"copy"}"#).unwrap();
    assert!(!clip_change.writes);
    assert_eq!(clip_change.params, json!({ "id": "c9", "action": "copy" }));

    let agent_put = route("PUT", "/v1/agent-status/ci-bot", br#"{"phase":"running"}"#).unwrap();
    assert!(agent_put.writes);
    assert_eq!(agent_put.params, json!({ "source": "ci-bot", "phase": "running" }));
    assert!(route("DELETE", "/v1/agent-status/ci-bot", b"").unwrap().writes);

    assert_eq!(
        route("POST", "/v1/notify", br#"{"source":"ci","title":"Done"}"#)
            .unwrap()
            .method,
        "notify"
    );
    assert_eq!(route("GET", "/v1/activities", b"").unwrap().method, "activities.list");
    assert_eq!(
        route("PUT", "/v1/activities/job-1", br#"{"source":"ci","title":"Build"}"#)
            .unwrap()
            .method,
        "activities.put"
    );
    assert_eq!(
        route("DELETE", "/v1/activities/job-1", b"").unwrap().method,
        "activities.remove"
    );
    assert_eq!(
        route("GET", "/v1/activities/job-1/wait?timeout=45", b"")
            .unwrap()
            .params,
        json!({ "id": "job-1", "timeout": 45 })
    );
    assert_eq!(
        route("POST", "/v1/ask", br#"{"source":"ci","title":"Ship?"}"#)
            .unwrap()
            .method,
        "ask"
    );
    assert_eq!(route("GET", "/v1/mcp/tools", b"").unwrap().method, "pluginTools.list");
    assert_eq!(
        route("POST", "/v1/mcp/tools/call", br#"{"name":"a__b"}"#)
            .unwrap()
            .method,
        "pluginTools.call"
    );
    assert_eq!(
        route("POST", "/v1/mcp/tools/cancel", br#"{"callId":"c1"}"#)
            .unwrap()
            .method,
        "pluginTools.cancel"
    );

    assert_eq!(route("POST", "/v1/health", b"").unwrap_err().status, 405);
    assert_eq!(route("DELETE", "/v1/notify", b"").unwrap_err().status, 405);
    assert_eq!(route("PUT", "/v1/mcp/tools", b"").unwrap_err().status, 405);
    assert_eq!(route("POST", "/v1/activities/job-1/wait", b"").unwrap_err().status, 405);

    for private_path in [
        "/v1/no-such-path",
        "/v1/set_builtin_plugin_enabled",
        "/v1/commands/todos.creditFocus",
        "/todos.list",
    ] {
        assert_eq!(route("POST", private_path, b"{}").unwrap_err().status, 404, "{private_path}");
    }

    assert_eq!(route("POST", "/v1/todos", b"[1,2,3]").unwrap_err().status, 400);
    assert_eq!(route("POST", "/v1/todos", b"{broken").unwrap_err().status, 400);

    let big = vec![b'x'; MAX_BODY_BYTES + 1];
    assert_eq!(route("POST", "/v1/todos", &big).unwrap_err().status, 413);
    assert_eq!(
        extract_body(Some(&Content::Bytes(Bytes(big)))).unwrap_err().status,
        413
    );
    assert_eq!(extract_body(Some(&Content::Blob(7))).unwrap_err().status, 413);
}

#[test]
fn feature_switches_answer_503_when_target_plugin_is_off() {
    for (method, needed) in [
        ("todos.list", TODOS_PLUGIN),
        ("note.get", NOTES_PLUGIN),
        ("agentStatus.report", AGENTS_PLUGIN),
        ("ask", AGENTS_PLUGIN),
        ("clipboard.change", AGENTS_PLUGIN),
        ("clipboard.list", CLIPBOARD_PLUGIN),
        ("notify", MESSAGES_PLUGIN),
        ("activities.put", MESSAGES_PLUGIN),
    ] {
        let err = check_with(method, |id| id != needed).expect_err(method);
        assert_eq!(err.status, 503, "{method}");
    }

    let mut roster = FeatureRoster::default();
    assert_eq!(roster.check("todos.list"), Ok(()));
    roster.update(&[
        fuyu_contracts_plugins::commands::Plugin {
            id: TODOS_PLUGIN.into(),
            title: "Todos".into(),
            on: false,
        },
        fuyu_contracts_plugins::commands::Plugin {
            id: MESSAGES_PLUGIN.into(),
            title: "Messages".into(),
            on: true,
        },
    ]);
    assert_eq!(roster.check("todos.list").unwrap_err().status, 503);
    assert_eq!(roster.check("notify"), Ok(()));
}

#[test]
fn notify_parses_strictly_and_enforces_source_and_rate_caps() {
    let ok = parse_notice(&json!({
        "source": "ci-1",
        "name": "  CI Bot ",
        "title": " Build green ",
        "body": "All tests passed",
    }))
    .expect("valid notice");
    assert_eq!(ok.duration_ms, 5_000);
    assert_eq!(ok.name.as_deref(), Some("CI Bot"));
    assert_eq!(ok.title, "Build green");

    for bad in [
        json!({ "source": "ci", "title": "Hi", "extra": 1 }),
        json!({ "source": "CI_UPPER", "title": "Hi" }),
        json!({ "source": "ci", "title": "   " }),
        json!({ "source": "ci", "title": "Hi", "durationMs": 999 }),
        json!({ "source": "ci", "title": "Hi", "durationMs": 30_001 }),
    ] {
        assert_eq!(parse_notice(&bad).unwrap_err().status, 400, "{bad}");
    }

    let mut senders = Senders::default();
    for step in 0..MAX_PER_WINDOW {
        let name = if step == 0 { Some("Runner") } else { None };
        let shown_name = senders.admit("ci", name, T0 + step as u64).expect("under limit");
        assert_eq!(shown_name, "Runner");
    }
    assert_eq!(senders.admit("ci", None, T0 + 500).unwrap_err().status, 429);
    assert!(senders.admit("ci", None, T0 + WINDOW_MS + 10).is_ok());

    let mut full = Senders::default();
    for idx in 0..MAX_SOURCES {
        let src = format!("s-{idx}");
        assert!(full.admit(&src, None, T0 + (idx as u64) * 10).is_ok());
    }
    assert_eq!(full.admit("s-overflow", None, T0 + 200).unwrap_err().status, 429);
    assert!(full.admit("s-overflow", None, T0 + WINDOW_MS + 5).is_ok());
    let listed = full.seen(&BTreeSet::from(["muted-only".to_owned()]));
    assert!(listed.iter().any(|item| item.source == "muted-only"));
    assert!(!listed.iter().any(|item| item.source == "s-0"));
}

#[test]
fn external_agent_reports_validate_fields_cap_at_sixteen_and_emit_remote_sessions() {
    assert!(parse_report(&json!({ "source": "box-1", "phase": "running", "agent": "claudeCode", "host": "dev" })).is_ok());
    for bad in [
        json!({ "source": "Bad", "phase": "running" }),
        json!({ "source": "ok", "phase": "stale" }),
        json!({ "source": "ok", "phase": "running", "agent": "unknownAgent" }),
        json!({ "source": "ok", "phase": "running", "host": "h".repeat(65) }),
    ] {
        assert_eq!(parse_report(&bad).unwrap_err().status, 400, "{bad}");
    }

    let mut store = ExternalAgentsStore::default();
    for idx in 0..16 {
        let params = json!({
            "source": format!("src-{idx}"),
            "phase": "running",
            "name": format!("Worker {idx}"),
            "title": "Compile",
            "host": if idx == 0 { Value::String("mac-mini".into()) } else { Value::Null },
            "agent": if idx == 0 { Value::String("codex".into()) } else { Value::Null },
        });
        assert!(store.report(&params, "Local API", T0).is_ok());
    }
    assert_eq!(
        store
            .report(&json!({ "source": "src-17", "phase": "running" }), "Local API", T0)
            .unwrap_err()
            .status,
        429
    );

    let sessions = store.to_harness_sessions(T0);
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].agent, "codex");
    assert!(sessions[0].remote);

    let stale_list = store.list(T0 + 10 * 60 * 1_000 + 1);
    assert_eq!(stale_list[0].phase, "stale");

    let updated = store
        .report(&json!({ "source": "src-0", "phase": "completed" }), "Local API", T0 + 2_000)
        .expect("updated");
    assert_eq!(updated.host.as_deref(), Some("mac-mini"));
    assert_eq!(updated.agent.as_deref(), Some("codex"));

    let cleared = store
        .clear_source(&json!({ "source": "src-0" }))
        .expect("cleared");
    assert_eq!(cleared, json!({ "cleared": 1 }));
}

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::mpsc,
    time::Duration,
};

use super::{
    build_client, get_wham, merge_codex_usage, parse_auth_json, parse_wham_reset_credits,
    parse_wham_usage, resolve_base_url, CodexAuth, DEFAULT_BASE_URL,
};
use crate::agent_status::{
    sessions::parse_timestamp_ms,
    usage::{AgentUsage, ResetCredit, UsageSource, UsageWindow},
};

#[test]
fn parses_auth_json_and_ignores_commented_base_url_in_config_toml() {
    let auth = parse_auth_json(r#"{"tokens":{"access_token":"tok_123","account_id":"acct_456"}}"#).unwrap();
    assert_eq!(auth.access_token, "tok_123");
    assert_eq!(auth.account_id.as_deref(), Some("acct_456"));

    let toml = r#"
        # chatgpt_base_url = "https://commented.example.com"
        model = "gpt-5.3-codex"
        chatgpt_base_url = "https://proxy.example.com/backend-api/" # inline comment
    "#;
    assert_eq!(
        resolve_base_url(Some(toml)).as_deref(),
        Some("https://proxy.example.com/backend-api")
    );
}

#[test]
fn codex_usage_address_is_https_or_this_computer() {
    let read = |address: &str| resolve_base_url(Some(&format!("chatgpt_base_url = \"{address}\"")));
    for address in [
        "https://proxy.example.com/backend-api",
        "HTTPS://Proxy.Example.com:8443",
        "http://127.0.0.1",
        "http://127.0.0.1:3425/backend-api",
        "http://localhost:8080",
        "HTTP://LocalHost:8080",
        "http://[::1]:8080/backend-api",
    ] {
        assert_eq!(read(address).as_deref(), Some(address), "{address}");
    }
    for address in [
        "http://proxy.example.com/backend-api",
        "HTTP://proxy.example.com",
        "http://192.168.1.5:3425",
        "http://127.0.0.1@example.com",
        "http://localhost:8080@example.com",
        "http://localhost.example.com",
        "http://127.0.0.1.example.com",
        "http://example.com/127.0.0.1",
        "http://[::2]:8080",
        "http://0.0.0.0:8080",
        "ftp://127.0.0.1",
        "localhost:8080",
        "https://",
    ] {
        assert_eq!(read(address), None, "{address}");
    }
}

#[test]
fn codex_usage_uses_the_default_address_only_when_none_is_set() {
    for config in [
        None,
        Some(""),
        Some("model = \"gpt-5.3-codex\""),
        Some("# chatgpt_base_url = \"http://proxy.example.com\""),
        Some("chatgpt_base_url = \"\""),
        Some("chatgpt_base_url = ' ' # empty"),
    ] {
        assert_eq!(resolve_base_url(config).as_deref(), Some(DEFAULT_BASE_URL), "{config:?}");
    }
    let two = "chatgpt_base_url = \"http://proxy.example.com\"\n[profiles.other]\nchatgpt_base_url = \"https://proxy.example.com\"";
    assert_eq!(resolve_base_url(Some(two)), None);
}

#[test]
fn codex_usage_on_this_computer_is_asked_directly_and_only_there() {
    let local = TcpListener::bind("127.0.0.1:0").unwrap();
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", local.local_addr().unwrap());
    let elsewhere = format!("http://{}", other.local_addr().unwrap());
    let answer = format!("HTTP/1.1 302 Found\r\nLocation: {elsewhere}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let (sender, asked) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = local.accept().unwrap();
        let mut request = Vec::new();
        let mut chunk = [0; 1024];
        while !request.windows(4).any(|end| end == b"\r\n\r\n") {
            let read = stream.read(&mut chunk).unwrap();
            assert_ne!(read, 0);
            request.extend_from_slice(&chunk[..read]);
        }
        stream.write_all(answer.as_bytes()).unwrap();
        sender.send(String::from_utf8(request).unwrap()).unwrap();
    });
    let client = build_client(&base, |builder| Some(builder.proxy(reqwest::Proxy::all(&elsewhere).unwrap()))).unwrap();
    let auth = CodexAuth { access_token: "tok_123".into(), account_id: None };
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let body = runtime.block_on(get_wham(&client, &format!("{base}/wham/usage"), &auth));

    assert_eq!(body, None);
    other.set_nonblocking(true).unwrap();
    assert!(other.accept().is_err());
    let request = asked.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(request.starts_with("GET /wham/usage "), "{request}");
}

#[test]
fn parses_wham_usage_windows_and_additional_model_limits() {
    let now = parse_timestamp_ms("2026-12-09T15:00:00Z").unwrap();
    let payload = r#"{
        "plan_type": "pro",
        "rate_limit": {
            "primary_window": {"used_percent": 34.5, "limit_window_seconds": 18000, "reset_at": 1796839200},
            "secondary_window": {"used_percent": 71.0, "limit_window_seconds": 604800, "reset_after_seconds": 86400}
        },
        "additional_rate_limits": [
            {
                "limit_name": "Codex Spark",
                "rate_limit": {
                    "primary_window": {"used_percent": 15.0, "limit_window_seconds": 18000, "reset_after_seconds": 3600}
                }
            }
        ]
    }"#;
    let usage = parse_wham_usage(payload, now).unwrap();
    assert_eq!(usage.plan.as_deref(), Some("Pro"));
    assert_eq!(usage.five_hour.as_ref().map(|w| w.used), Some(34.5));
    assert_eq!(usage.seven_day.as_ref().map(|w| w.used), Some(71.0));
    assert_eq!(usage.models.len(), 1);
    assert_eq!(usage.models[0].name, "Codex Spark");
    assert_eq!(usage.models[0].used, 15.0);

    let monthly_payload = r#"{
        "plan_type": "go",
        "rate_limit": {
            "secondary_window": {"used_percent": 6.0, "limit_window_seconds": 2592000, "reset_after_seconds": 1728000}
        }
    }"#;
    let monthly = parse_wham_usage(monthly_payload, now).unwrap();
    assert_eq!(monthly.plan.as_deref(), Some("Go"));
    assert_eq!(monthly.five_hour, None);
    assert_eq!(monthly.seven_day, None);
    assert_eq!(monthly.models.len(), 1);
    assert_eq!(monthly.models[0].name, "month");
    assert_eq!(monthly.models[0].used, 6.0);
}

#[test]
fn parses_wham_reset_credits_skipping_spent_and_expired() {
    let now = parse_timestamp_ms("2026-12-09T15:00:00Z").unwrap();
    let payload = r#"{
        "available_count": 2,
        "credits": [
            {"id": "c_late", "status": "available", "expires_at": "2026-12-20T00:00:00Z"},
            {"id": "c_soon", "status": "available", "expires_at": "2026-12-10T18:00:00Z"},
            {"id": "c_used", "status": "redeemed", "expires_at": "2026-12-25T00:00:00Z"},
            {"id": "c_old", "status": "available", "expires_at": "2026-12-01T00:00:00Z"}
        ]
    }"#;
    let credits = parse_wham_reset_credits(payload, now);
    assert_eq!(credits.len(), 2);
    assert_eq!(credits[0].id, "c_soon");
    assert_eq!(credits[1].id, "c_late");
    assert_eq!(
        credits[0].redeem_url.as_deref(),
        Some("https://chatgpt.com/codex/settings/usage")
    );
}

#[test]
fn merges_local_and_oauth_usage_keeping_fresher_windows_and_credits() {
    let local = AgentUsage {
        updated_at: Some(200),
        five_hour: Some(UsageWindow { name: String::new(), used: 40.0, resets_at: Some(500) }),
        seven_day: None,
        models: Vec::new(),
        plan: Some("Plus".to_string()),
        source: UsageSource::Codex,
        error: None,
        reset_credits: Vec::new(),
    };
    let oauth = AgentUsage {
        updated_at: Some(150),
        five_hour: Some(UsageWindow { name: String::new(), used: 10.0, resets_at: Some(500) }),
        seven_day: None,
        models: Vec::new(),
        plan: None,
        source: UsageSource::Codex,
        error: None,
        reset_credits: vec![ResetCredit {
            id: "c1".to_string(),
            remaining: 1,
            total: 1,
            expires_at: Some(900),
            redeem_url: None,
        }],
    };
    let merged = merge_codex_usage(Some(local), Some(oauth)).unwrap();
    assert_eq!(merged.five_hour.as_ref().map(|w| w.used), Some(40.0));
    assert_eq!(merged.reset_credits.len(), 1);
}

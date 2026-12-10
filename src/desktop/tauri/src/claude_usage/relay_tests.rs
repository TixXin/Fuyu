use std::{
    collections::HashMap,
    io::{Read, Write},
    net::TcpListener,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread,
};

use super::*;

#[derive(Default)]
struct MemoryStore {
    limit_bytes: Option<usize>,
    entries: Mutex<HashMap<String, String>>,
}

impl MemoryStore {
    fn with_windows_limit() -> Self {
        Self { limit_bytes: Some(2560), entries: Mutex::new(HashMap::new()) }
    }

    fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.entries.lock().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, account: &str) -> Result<Option<String>, UserError> {
        Ok(self.entries.lock().unwrap().get(account).cloned())
    }

    fn set(&self, account: &str, value: &str) -> Result<(), UserError> {
        if let Some(limit) = self.limit_bytes {
            if utf16_bytes(value) > limit {
                return Err(UserError::new("credential.save", "Windows credential blob exceeds 2560 bytes."));
            }
        }
        self.entries.lock().unwrap().insert(account.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), UserError> {
        self.entries.lock().unwrap().remove(account);
        Ok(())
    }
}

#[test]
fn relay_addresses_drop_trailing_slashes_and_api_v1_paths() {
    assert_eq!(normalize_url(" https://api.example.com/ ").ok().as_deref(), Some("https://api.example.com"));
    assert_eq!(normalize_url("https://relay.example.com/v1/").ok().as_deref(), Some("https://relay.example.com"));
    assert_eq!(normalize_url("https://sub.example.com/api/v1/").ok().as_deref(), Some("https://sub.example.com"));
    assert_eq!(normalize_url("http://127.0.0.1:3000").ok().as_deref(), Some("http://127.0.0.1:3000"));
    for bad in ["", "api.example.com", "ftp://example.com", "https://example.com/?key=1"] {
        assert_eq!(normalize_url(bad).map_err(|failure| failure.code().to_string()), Err("relayBalance.url".to_string()), "{bad}");
    }
}

#[test]
fn openrouter_balance_is_credits_minus_usage_or_the_key_limit() {
    let credits = r#"{"data":{"total_credits":25,"total_usage":7.125}}"#;
    assert_eq!(openrouter_credits(credits).ok(), Some(17.875));
    assert_eq!(openrouter_credits("<html>").map_err(|failure| failure.kind), Err(UsageErrorKind::InvalidResponse));
    assert_eq!(openrouter_key_left(r#"{"data":{"limit":10,"limit_remaining":"4.5"}}"#).ok(), Some(4.5));
    assert_eq!(openrouter_key_left(r#"{"data":{"limit":null,"limit_remaining":null}}"#).map_err(|failure| failure.kind), Err(UsageErrorKind::Forbidden));
}

#[test]
fn newapi_balance_subtracts_usage_given_in_cents() {
    let subscription = r#"{"object":"billing_subscription","hard_limit_usd":50,"system_hard_limit_usd":50}"#;
    assert_eq!(newapi_balance(subscription, r#"{"object":"list","total_usage":1234.5}"#).ok(), Some(37.655));
    assert_eq!(newapi_balance("{}", r#"{"total_usage":0}"#).map_err(|failure| failure.kind), Err(UsageErrorKind::InvalidResponse));
    assert_eq!(wallet(37.655).total, "37.66");
}

#[test]
fn sub2api_parsers_handle_me_usage_and_refresh_payloads() {
    assert_eq!(
        sub2api_me_balance(r#"{"code":0,"data":{"balance":18.75,"currency":"USD"}}"#).ok(),
        Some((18.75, "USD".to_string()))
    );
    assert_eq!(
        sub2api_me_balance(r#"{"data":{"user":{"balance":"42.5","currency":"cny"}}}"#).ok(),
        Some((42.5, "CNY".to_string()))
    );
    assert_eq!(
        sub2api_usage_balance(r#"{"remaining":12.3,"unit":"USD","quota":{"total":50,"remaining":12.3}}"#).ok(),
        Some((12.3, "USD".to_string()))
    );
    assert_eq!(
        sub2api_refresh_tokens(r#"{"data":{"access_token":"jwt-new","refresh_token":"rt-new"}}"#).ok(),
        Some(("jwt-new".to_string(), Some("rt-new".to_string())))
    );
    assert_eq!(
        sub2api_refresh_tokens(r#"{"token":"jwt-only"}"#).ok(),
        Some(("jwt-only".to_string(), None))
    );
    assert_eq!(
        sub2api_me_balance("{}").map_err(|failure| failure.kind),
        Err(UsageErrorKind::InvalidResponse)
    );
}

#[test]
fn sub2api_input_accepts_plain_tokens_or_auth_json() {
    let (key, refresh) = parse_sub2api_input(
        r#"{"access_token":"eyJ.a.b","refresh_token":"rt-123"}"#,
        None,
    )
    .unwrap();
    assert_eq!(key, "eyJ.a.b");
    assert_eq!(refresh.as_deref(), Some("rt-123"));

    let (key, refresh) = parse_sub2api_input("eyJ.x.y", Some("rt-explicit")).unwrap();
    assert_eq!(key, "eyJ.x.y");
    assert_eq!(refresh.as_deref(), Some("rt-explicit"));

    assert!(parse_sub2api_input("has space", None).is_err());
    assert!(parse_sub2api_input("{}", None).is_err());
}

#[test]
fn statuses_and_provider_names_are_read_strictly() {
    assert!(status_error(RelayProvider::NewApi, 200).is_none());
    assert_eq!(status_error(RelayProvider::NewApi, 401).map(|failure| failure.kind), Some(UsageErrorKind::LoginRequired));
    assert_eq!(status_error(RelayProvider::OpenRouter, 403).map(|failure| failure.kind), Some(UsageErrorKind::Forbidden));
    assert_eq!(status_error(RelayProvider::OpenRouter, 500).map(|failure| failure.kind), Some(UsageErrorKind::Http));
    assert_eq!(RelayProvider::parse("newapi").ok(), Some(RelayProvider::NewApi));
    assert_eq!(RelayProvider::parse("sub2api").ok(), Some(RelayProvider::Sub2Api));
    assert!(RelayProvider::parse("glm").is_err());
}

#[test]
fn chunked_store_splits_over_windows_2560_byte_limit_and_cleans_up() {
    let store = MemoryStore::with_windows_limit();
    let long_jwt = format!("eyJhbGciOiJSUzI1NiJ9.{}.sig", "a".repeat(2200));
    let long_refresh = format!("rt_{}", "b".repeat(1400));

    assert!(save_key_in(
        &store,
        RelayProvider::Sub2Api,
        &long_jwt,
        Some("https://sub.example.com/api/v1/"),
        Some(&long_refresh),
    )
    .unwrap());

    let keys = store.keys();
    assert!(keys.len() >= 4, "expected manifest plus >= 3 chunks, got {keys:?}");
    for key in &keys {
        let value = store.get(key).unwrap().unwrap();
        assert!(utf16_bytes(&value) <= 2560, "chunk {key} exceeded 2560 bytes");
    }

    let loaded = read_stored_from(&store, RelayProvider::Sub2Api).unwrap().unwrap();
    assert_eq!(loaded.key, long_jwt);
    assert_eq!(loaded.refresh_token.as_deref(), Some(long_refresh.as_str()));
    assert_eq!(loaded.url.as_deref(), Some("https://sub.example.com"));

    assert!(save_key_in(
        &store,
        RelayProvider::Sub2Api,
        "short-token",
        Some("https://sub.example.com"),
        None,
    )
    .unwrap());
    assert_eq!(store.keys(), vec!["sub2api".to_string()]);
    let shrunk = read_stored_from(&store, RelayProvider::Sub2Api).unwrap().unwrap();
    assert_eq!(shrunk.key, "short-token");
    assert_eq!(shrunk.refresh_token, None);

    assert!(save_key_in(
        &store,
        RelayProvider::Sub2Api,
        &long_jwt,
        Some("https://sub.example.com"),
        Some(&long_refresh),
    )
    .unwrap());
    assert!(!save_key_in(&store, RelayProvider::Sub2Api, "", None, None).unwrap());
    assert!(store.keys().is_empty());
    assert_eq!(read_stored_from(&store, RelayProvider::Sub2Api).unwrap(), None);
}

#[test]
fn chunk_splitter_respects_utf16_boundaries_for_multibyte_chars() {
    let payload = "🔑".repeat(600);
    let chunks = split_utf16_chunks(&payload, MAX_CHUNK_UTF16_BYTES);
    assert!(chunks.len() >= 2);
    for chunk in &chunks {
        assert!(utf16_bytes(chunk) <= MAX_CHUNK_UTF16_BYTES);
    }
    assert_eq!(chunks.concat(), payload);
}

#[test]
fn sub2api_refreshes_on_401_and_retries_auth_me() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_server = Arc::clone(&hits);

    let server = thread::spawn(move || {
        for _ in 0..3 {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        buffer.extend_from_slice(&chunk[..n]);
                        let text = String::from_utf8_lossy(&buffer);
                        if let Some(header_end) = text.find("\r\n\r\n") {
                            let headers = &text[..header_end];
                            let content_length = headers
                                .lines()
                                .find_map(|line| {
                                    let (k, v) = line.split_once(':')?;
                                    k.eq_ignore_ascii_case("content-length").then(|| v.trim().parse::<usize>().ok())?
                                })
                                .unwrap_or(0);
                            if buffer.len() >= header_end + 4 + content_length {
                                break;
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            let request = String::from_utf8_lossy(&buffer);
            let first_line = request.lines().next().unwrap_or("");
            let lowered = request.to_ascii_lowercase();
            hits_server.fetch_add(1, Ordering::SeqCst);

            let (status, body) = if first_line.starts_with("GET /api/v1/auth/me ") {
                if lowered.contains("authorization: bearer fresh-jwt") {
                    ("200 OK", r#"{"code":0,"data":{"balance":23.45,"currency":"USD"}}"#)
                } else {
                    ("401 Unauthorized", r#"{"error":"token expired"}"#)
                }
            } else if first_line.starts_with("POST /api/v1/auth/refresh ") {
                assert!(request.contains("old-refresh"));
                ("200 OK", r#"{"code":0,"data":{"access_token":"fresh-jwt","refresh_token":"fresh-refresh"}}"#)
            } else {
                ("404 Not Found", "{}")
            };
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });

    let stored = Stored {
        key: "expired-jwt".to_string(),
        url: Some(format!("http://{addr}")),
        refresh_token: Some("old-refresh".to_string()),
    };
    let result = tauri::async_runtime::block_on(async {
        let http = client(None).unwrap();
        ask_sub2api(&http, &stored).await.unwrap()
    });
    server.join().unwrap();

    assert_eq!(hits.load(Ordering::SeqCst), 3);
    assert_eq!(result.balance, 23.45);
    assert_eq!(result.currency, "USD");
    let refreshed = result.refreshed.expect("expected refreshed credentials");
    assert_eq!(refreshed.key, "fresh-jwt");
    assert_eq!(refreshed.refresh_token.as_deref(), Some("fresh-refresh"));
}

#[test]
fn sub2api_falls_back_to_v1_usage_for_api_keys_without_refresh_token() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let server = thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 4096];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..read]);
            let first_line = request.lines().next().unwrap_or("");
            let (status, body) = if first_line.starts_with("GET /api/v1/auth/me ") {
                ("401 Unauthorized", r#"{"error":"jwt required"}"#)
            } else if first_line.starts_with("GET /v1/usage ") {
                ("200 OK", r#"{"remaining":88.5,"unit":"USD"}"#)
            } else {
                ("404 Not Found", "{}")
            };
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });

    let stored = Stored {
        key: "sk-sub2api-key".to_string(),
        url: Some(format!("http://{addr}")),
        refresh_token: None,
    };
    let result = tauri::async_runtime::block_on(async {
        let http = client(None).unwrap();
        ask_sub2api(&http, &stored).await.unwrap()
    });
    server.join().unwrap();

    assert_eq!(result.balance, 88.5);
    assert_eq!(result.currency, "USD");
    assert_eq!(result.refreshed, None);
}

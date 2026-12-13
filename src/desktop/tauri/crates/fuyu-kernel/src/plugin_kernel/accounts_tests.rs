use std::{collections::HashMap, io::Read, net::TcpListener, sync::Mutex, time::Duration};

use serde_json::json;

use super::{account_of, authorize_url, challenge, check_provider, check_request, code_from, forget, form, load, needs_refresh, save, status_of, stored_from, usable, verifier, wait_for_code, SignInProvider, Stored, Vault};

#[derive(Default)]
struct MemoryVault(Mutex<HashMap<(String, String), String>>);

impl Vault for MemoryVault {
    fn get(&self, service: &str, name: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(&(service.to_owned(), name.to_owned())).cloned())
    }
    fn set(&self, service: &str, name: &str, value: &str) -> Result<(), String> {
        self.0.lock().unwrap().insert((service.to_owned(), name.to_owned()), value.to_owned());
        Ok(())
    }
    fn delete(&self, service: &str, name: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(&(service.to_owned(), name.to_owned()));
        Ok(())
    }
}

fn provider() -> SignInProvider {
    serde_json::from_value(json!({ "authorizeUrl": "https://auth.example.com/authorize?audience=x", "exchangeUrl": "https://auth.example.com/token", "clientId": "fuyu app", "scopes": ["calendar.read", "offline"], "extraParams": { "prompt": "consent" } })).unwrap()
}

#[test]
fn the_pkce_challenge_is_the_unpadded_base64url_sha256_of_the_verifier() {
    assert_eq!(challenge("dBjftJeZ4CVP-mJ92K9mWCvTXK6Rzqfh7bf3JtWzTqk"), "bfwUyyyzmg2sDgGawi1qYomrOasJCdaTeVQHgNYpzbU", "worked out separately with Python's hashlib and base64");
    let first = verifier().unwrap();
    assert_eq!(first.len(), 43);
    assert_ne!(first, verifier().unwrap(), "every sign-in gets a fresh verifier");
}

#[test]
fn the_authorization_page_gets_the_code_flow_with_pkce_and_state() {
    let url = reqwest::Url::parse(&authorize_url(&provider(), "http://127.0.0.1:5000/callback", "st4te", "v3rifier").unwrap()).unwrap();
    let pairs: HashMap<String, String> = url.query_pairs().into_owned().collect();
    assert_eq!(pairs["audience"], "x", "the provider's own query stays");
    assert_eq!(pairs["response_type"], "code");
    assert_eq!(pairs["client_id"], "fuyu app");
    assert_eq!(pairs["redirect_uri"], "http://127.0.0.1:5000/callback");
    assert_eq!(pairs["state"], "st4te");
    assert_eq!(pairs["code_challenge"], challenge("v3rifier"));
    assert_eq!(pairs["code_challenge_method"], "S256");
    assert_eq!(pairs["scope"], "calendar.read offline");
    assert_eq!(pairs["prompt"], "consent");
}

#[test]
fn only_https_providers_with_a_client_id_are_accepted() {
    assert!(check_provider(&provider()).is_ok());
    let plain: SignInProvider = serde_json::from_value(json!({ "authorizeUrl": "http://auth.example.com/a", "exchangeUrl": "https://auth.example.com/t", "clientId": "x" })).unwrap();
    assert!(check_provider(&plain).is_err());
    let nobody: SignInProvider = serde_json::from_value(json!({ "authorizeUrl": "https://auth.example.com/a", "exchangeUrl": "https://auth.example.com/t", "clientId": " " })).unwrap();
    assert!(check_provider(&nobody).is_err());
}

#[test]
fn the_callback_must_carry_this_sign_ins_state() {
    assert_eq!(code_from("GET /callback?code=abc&state=s1 HTTP/1.1", "s1"), Ok(Some("abc".into())));
    assert_eq!(code_from("GET /favicon.ico HTTP/1.1", "s1"), Ok(None), "other requests from the browser are not the answer");
    assert!(code_from("GET /callback?code=abc&state=other HTTP/1.1", "s1").is_err(), "a forged answer is refused");
    assert!(code_from("GET /callback?error=access_denied&state=s1 HTTP/1.1", "s1").unwrap_err().contains("access_denied"));
}

#[test]
fn the_loopback_port_takes_one_answer_and_tells_the_browser_it_is_done() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let browser = std::thread::spawn(move || {
        let mut stray = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        std::io::Write::write_all(&mut stray, b"GET /favicon.ico HTTP/1.1\r\n\r\n").unwrap();
        let mut ignored = String::new();
        let _ = stray.read_to_string(&mut ignored);
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        std::io::Write::write_all(&mut stream, b"GET /callback?code=xyz&state=s2 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut page = String::new();
        stream.read_to_string(&mut page).unwrap();
        page
    });
    assert_eq!(wait_for_code(&listener, "s2", Duration::from_secs(10)), Ok("xyz".into()));
    let page = browser.join().unwrap();
    assert!(page.starts_with("HTTP/1.1 200") && page.contains("Signed in"));
    assert!(wait_for_code(&listener, "s3", Duration::from_millis(300)).is_err(), "nobody answering ends the wait");
}

#[test]
fn token_requests_are_form_encoded() {
    assert_eq!(form(&[("grant_type", "authorization_code"), ("redirect_uri", "http://127.0.0.1:1/callback"), ("code", "a b+c")]), "grant_type=authorization_code&redirect_uri=http%3A%2F%2F127.0.0.1%3A1%2Fcallback&code=a+b%2Bc");
}

#[test]
fn a_token_answer_is_kept_with_its_expiry_and_a_refresh_keeps_the_old_refresh_token() {
    let first = stored_from(&json!({ "access_token": "A1", "refresh_token": "R1", "expires_in": 3600, "token_type": "Bearer" }), 1_000, "https://t", "c", None, &["s".into()]).unwrap();
    assert_eq!(first.expires_at, Some(3_601_000));
    assert_eq!(first.scopes, vec!["s".to_owned()]);
    let renewed = stored_from(&json!({ "access_token": "A2", "expires_in": 60, "scope": "s t" }), 5_000, "https://t", "c", Some(&first), &[]).unwrap();
    assert_eq!(renewed.refresh_token.as_deref(), Some("R1"), "providers that do not rotate keep the old refresh token");
    assert_eq!(renewed.scopes, vec!["s".to_owned(), "t".to_owned()]);
    assert!(stored_from(&json!({ "error": "invalid_grant", "error_description": "revoked" }), 0, "https://t", "c", Some(&first), &[]).unwrap_err().contains("revoked"));
    assert!(needs_refresh(&renewed, 5_000), "a token with a minute left is refreshed first");
    assert!(!needs_refresh(&first, 1_000));
}

#[test]
fn accounts_are_kept_apart_from_the_plugins_own_secrets() {
    let vault = MemoryVault::default();
    let stored = Stored { access_token: "A".into(), token_type: "Bearer".into(), refresh_token: Some("R".into()), expires_at: Some(9), scopes: vec![], exchange_url: "https://t".into(), client_id: "c".into() };
    save(&vault, "@ann/cal", "work", &stored).unwrap();
    assert_eq!(load(&vault, "@ann/cal", "work").unwrap(), Some(stored.clone()));
    assert_eq!(load(&vault, "@ann/other", "work").unwrap(), None, "another plugin cannot read it");
    assert!(vault.get(&super::secrets::service_of("@ann/cal"), "work").unwrap().is_none(), "secrets/v1 of the same plugin cannot read the refresh token");
    assert_eq!(status_of("work", Some(&stored)).expires_at, Some(9));
    assert_eq!(account_of(None).unwrap(), "default");
    assert!(account_of(Some("a b".into())).is_err());
}

#[test]
fn signed_requests_go_only_over_https_with_the_usual_methods() {
    assert_eq!(check_request("https://api.example.com/v1/me", "get").unwrap(), reqwest::Method::GET);
    assert!(check_request("http://api.example.com/v1/me", "GET").is_err(), "the token never goes over plain http");
    assert!(check_request("https://api.example.com/", "TRACE").is_err());
    assert!(check_request("not a url", "GET").is_err());
}

fn stale() -> Stored {
    Stored { access_token: "A1".into(), token_type: "Bearer".into(), refresh_token: Some("R1".into()), expires_at: Some(1_000), scopes: vec![], exchange_url: "https://t".into(), client_id: "c".into() }
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

#[test]
fn a_refresh_that_fails_says_to_sign_in_again_and_keeps_what_was_stored() {
    let vault = MemoryVault::default();
    save(&vault, "@ann/cal", "work", &stale()).unwrap();
    let offline = block_on(usable(&vault, "@ann/cal", "work", 5_000, |_, _| async { Err("could not reach the provider: dns error".to_owned()) })).unwrap_err();
    assert_eq!(offline.code, "expired");
    assert!(offline.message.contains("work needs signing in again") && offline.message.contains("could not reach the provider"), "{}", offline.message);
    let revoked = block_on(usable(&vault, "@ann/cal", "work", 5_000, |_, _| async { Ok(json!({ "error": "invalid_grant", "error_description": "revoked" })) })).unwrap_err();
    assert_eq!(revoked.code, "expired");
    assert!(revoked.message.contains("revoked"), "{}", revoked.message);
    assert_eq!(load(&vault, "@ann/cal", "work").unwrap(), Some(stale()), "a failed refresh does not lose the account");
    let once = Stored { refresh_token: None, ..stale() };
    save(&vault, "@ann/cal", "once", &once).unwrap();
    let no_way = block_on(usable(&vault, "@ann/cal", "once", 5_000, |_, _| async { Err("never asked".to_owned()) })).unwrap_err();
    assert_eq!(no_way.code, "expired");
    assert!(no_way.message.contains("no way to renew"), "{}", no_way.message);
}

#[test]
fn a_token_about_to_run_out_is_renewed_at_the_same_exchange_address_before_it_is_used() {
    let vault = MemoryVault::default();
    save(&vault, "@ann/cal", "work", &stale()).unwrap();
    let sent = Mutex::new(None);
    let renewed = block_on(usable(&vault, "@ann/cal", "work", 5_000, |url, body| {
        *sent.lock().unwrap() = Some((url, body));
        async { Ok(json!({ "access_token": "A2", "expires_in": 3600 })) }
    }))
    .unwrap();
    assert_eq!(sent.into_inner().unwrap(), Some(("https://t".to_owned(), "grant_type=refresh_token&refresh_token=R1&client_id=c".to_owned())));
    assert_eq!((renewed.access_token.as_str(), renewed.refresh_token.as_deref()), ("A2", Some("R1")));
    assert_eq!(load(&vault, "@ann/cal", "work").unwrap(), Some(renewed.clone()));
    let fresh = block_on(usable(&vault, "@ann/cal", "work", 6_000, |_, _| async { Err("never asked".to_owned()) })).unwrap();
    assert_eq!(fresh, renewed, "a token with time left is used as it is");
}

#[test]
fn signing_out_deletes_that_account_and_leaves_the_others() {
    let vault = MemoryVault::default();
    save(&vault, "@ann/cal", "work", &stale()).unwrap();
    save(&vault, "@ann/cal", "home", &stale()).unwrap();
    let status = forget(&vault, "@ann/cal", "work").unwrap();
    assert!(!status.signed_in);
    assert_eq!(load(&vault, "@ann/cal", "work").unwrap(), None);
    assert!(load(&vault, "@ann/cal", "home").unwrap().is_some());
    let gone = block_on(usable(&vault, "@ann/cal", "work", 0, |_, _| async { Err("never asked".to_owned()) })).unwrap_err();
    assert_eq!(gone.code, "signed-out");
}

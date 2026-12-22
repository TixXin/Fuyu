use std::{
    io::{Read, Write},
    net::TcpStream,
    sync::Arc,
    time::Duration,
};

use super::hook_auth::{
    body_hash, hmac_sha256, reply_signature, request_signature, unix_seconds, verify, Rejection, SeenNonces, SignedRequest,
};
use super::http::{check_access, HttpRequest};
use super::remote_hooks::{clock_off, outdated};
use super::server::listen;
use super::tests::TOKEN;

const NONCE: &str = "00112233445566778899aabbccddeeff";
const PATH: &str = "/codex/permission-request";
const BODY: &[u8] = br#"{"session_id":"s","tool_name":"Bash"}"#;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn hmac_matches_the_rfc_4231_vectors() {
    assert_eq!(hex(&hmac_sha256(&[0x0b; 20], b"Hi There")), "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
    assert_eq!(hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    assert_eq!(
        hex(&hmac_sha256(&[0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First")),
        "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
    );
}

#[test]
fn a_signature_made_with_the_shared_token_matches_a_plain_hmac() {
    let message = format!("fuyu-approval-request\n{NONCE}\n1700000000\n{PATH}\n{}", body_hash(BODY));
    assert_eq!(request_signature(TOKEN, NONCE, "1700000000", PATH, BODY), hex(&hmac_sha256(TOKEN.as_bytes(), message.as_bytes())));
    let reply = format!("fuyu-approval-response\n{NONCE}\n{}\n{}", body_hash(BODY), body_hash(b"{}"));
    assert_eq!(reply_signature(TOKEN, NONCE, &body_hash(BODY), &body_hash(b"{}")), hex(&hmac_sha256(TOKEN.as_bytes(), reply.as_bytes())));
}

fn signed<'a>(signature: &'a str, time: &'a str, path: &'a str, body: &'a [u8]) -> SignedRequest<'a> {
    SignedRequest { nonce: NONCE, time, signature, path, body }
}

#[test]
fn only_a_fresh_request_signed_with_the_token_is_accepted_once() {
    let now = 1_700_000_000;
    let time = now.to_string();
    let good = request_signature(TOKEN, NONCE, &time, PATH, BODY);
    let seen = SeenNonces::default();
    let other_key = request_signature(&"f".repeat(64), NONCE, &time, PATH, BODY);
    assert_eq!(verify(&signed(&other_key, &time, PATH, BODY), TOKEN, now, &seen), Err(Rejection::WrongSignature));
    assert_eq!(verify(&signed(&good, &time, "/claude/activity", BODY), TOKEN, now, &seen), Err(Rejection::WrongSignature));
    assert_eq!(verify(&signed(&good, &time, PATH, b"{}"), TOKEN, now, &seen), Err(Rejection::WrongSignature));
    assert_eq!(verify(&signed(&good, &time, PATH, BODY), TOKEN, now + 301, &seen), Err(Rejection::Stale));
    assert_eq!(verify(&signed(&other_key, &time, PATH, BODY), TOKEN, now + 301, &seen), Err(Rejection::WrongSignature), "only the key holder learns about the clock");
    assert_eq!(verify(&signed(&good, "soon", PATH, BODY), TOKEN, now, &seen), Err(Rejection::Malformed));
    let short = SignedRequest { nonce: "abc", ..signed(&good, &time, PATH, BODY) };
    assert_eq!(verify(&short, TOKEN, now, &seen), Err(Rejection::Malformed));
    assert_eq!(verify(&signed(&good, &time, PATH, BODY), TOKEN, now + 299, &seen), Ok(()));
    assert_eq!(verify(&signed(&good, &time, PATH, BODY), TOKEN, now, &seen), Err(Rejection::Replayed));
}

fn request(headers: &[(&str, &str)], body: &[u8]) -> HttpRequest {
    let mut all = vec![("host".to_string(), "127.0.0.1:47830".to_string())];
    all.extend(headers.iter().map(|(name, value)| (name.to_string(), value.to_string())));
    HttpRequest { method: "POST".into(), path: PATH.into(), headers: all, body: body.to_vec() }
}

#[test]
fn a_signed_request_needs_no_token_and_gets_a_reply_key() {
    let time = unix_seconds().to_string();
    let signature = request_signature(TOKEN, NONCE, &time, PATH, BODY);
    let headers = [("x-fuyu-nonce", NONCE), ("x-fuyu-time", time.as_str()), ("x-fuyu-signature", signature.as_str())];
    let seen = SeenNonces::default();
    let access = check_access(&request(&headers, BODY), TOKEN, 47830, &seen, unix_seconds()).unwrap();
    let reply = access.reply.unwrap();
    assert_eq!((reply.key.as_str(), reply.nonce.as_str(), reply.request_hash), (TOKEN, NONCE, body_hash(BODY)));
    assert_eq!(check_access(&request(&headers, BODY), TOKEN, 47830, &seen, unix_seconds()).unwrap_err().status, 401, "replayed");
    let wrong = request_signature(&"e".repeat(64), "ffeeddccbbaa99887766554433221100", &time, PATH, BODY);
    let forged = [("x-fuyu-nonce", "ffeeddccbbaa99887766554433221100"), ("x-fuyu-time", time.as_str()), ("x-fuyu-signature", wrong.as_str())];
    assert_eq!(check_access(&request(&forged, BODY), TOKEN, 47830, &seen, unix_seconds()).unwrap_err().status, 401);
}

#[test]
fn a_bearer_request_from_an_older_hook_still_gets_in_and_is_signed_only_when_it_sends_a_nonce() {
    let bearer = format!("Bearer {TOKEN}");
    let seen = SeenNonces::default();
    let old = check_access(&request(&[("authorization", &bearer)], BODY), TOKEN, 47830, &seen, 0).unwrap();
    assert_eq!(old.reply, None);
    let with_nonce = check_access(&request(&[("authorization", &bearer), ("x-fuyu-nonce", NONCE)], BODY), TOKEN, 47830, &seen, 0).unwrap();
    assert_eq!(with_nonce.reply.map(|reply| reply.nonce), Some(NONCE.to_string()));
}

#[test]
fn the_island_signs_its_reply_over_the_nonce_and_both_bodies() {
    let (_shared, port) = listen(0, TOKEN.into(), Duration::from_secs(5), Arc::new(|_| {})).unwrap();
    let time = unix_seconds().to_string();
    let signature = request_signature(TOKEN, NONCE, &time, PATH, BODY);
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        stream,
        "POST {PATH} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nX-Fuyu-Nonce: {NONCE}\r\nX-Fuyu-Time: {time}\r\nX-Fuyu-Signature: {signature}\r\nContent-Length: {}\r\n\r\n",
        BODY.len()
    )
    .unwrap();
    stream.write_all(BODY).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("HTTP/1.1 200"), "{answer}");
    let sent = head.lines().find_map(|line| line.strip_prefix("X-Fuyu-Signature: ")).unwrap();
    assert_eq!(sent, reply_signature(TOKEN, NONCE, &body_hash(BODY), &body_hash(body.as_bytes())));
    assert!(!head.contains(TOKEN));
}

#[test]
fn a_remote_host_counts_as_outdated_until_its_hooks_sign() {
    const HOST: &str = "hook-auth-test-box";
    let (_shared, port) = listen(0, TOKEN.into(), Duration::from_secs(5), Arc::new(|_| {})).unwrap();
    let token = super::config::remote_token(TOKEN, HOST);
    let post = |auth: String| {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(
            stream,
            "POST {PATH} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Fuyu-Remote: {HOST}\r\n{auth}Content-Length: {}\r\n\r\n",
            BODY.len()
        )
        .unwrap();
        stream.write_all(BODY).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    };
    assert!(post("Authorization: Bearer wrong\r\n".into()).starts_with("HTTP/1.1 401"));
    assert!(!outdated(HOST), "a rejected request says nothing about the hooks");
    assert!(post(format!("Authorization: Bearer {token}\r\n")).starts_with("HTTP/1.1 200"));
    assert!(outdated(HOST));
    let time = unix_seconds().to_string();
    let signature = request_signature(&token, NONCE, &time, PATH, BODY);
    assert!(post(format!("X-Fuyu-Nonce: {NONCE}\r\nX-Fuyu-Time: {time}\r\nX-Fuyu-Signature: {signature}\r\n")).starts_with("HTTP/1.1 200"));
    assert!(!outdated(HOST));
}

#[test]
fn a_remote_host_with_a_clock_far_off_is_pointed_out_until_a_request_gets_in() {
    const HOST: &str = "clock-test-box";
    let key = super::config::remote_token(TOKEN, HOST);
    let seen = SeenNonces::default();
    let now = 1_700_000_000;
    let (_shared, port) = listen(0, TOKEN.into(), Duration::from_secs(5), Arc::new(|_| {})).unwrap();
    let send = |key: &str, time: u64| {
        let time = time.to_string();
        let signature = request_signature(key, NONCE, &time, PATH, BODY);
        let headers = [("x-fuyu-remote", HOST), ("x-fuyu-nonce", NONCE), ("x-fuyu-time", &time), ("x-fuyu-signature", &signature)];
        check_access(&request(&headers, BODY), TOKEN, 47830, &seen, now).map(|access| access.remote).map_err(|error| error.status)
    };
    assert_eq!(send(&"f".repeat(64), now - 301), Err(401));
    assert!(!clock_off(HOST), "a request without the host's token says nothing about its clock");
    assert_eq!(send(&key, now - 301), Err(401));
    assert!(clock_off(HOST));

    let time = unix_seconds().to_string();
    let signature = request_signature(&key, NONCE, &time, PATH, BODY);
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        stream,
        "POST {PATH} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Fuyu-Remote: {HOST}\r\nX-Fuyu-Nonce: {NONCE}\r\nX-Fuyu-Time: {time}\r\nX-Fuyu-Signature: {signature}\r\nContent-Length: {}\r\n\r\n",
        BODY.len()
    )
    .unwrap();
    stream.write_all(BODY).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(!clock_off(HOST));
}

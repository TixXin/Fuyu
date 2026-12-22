use std::{
    collections::{HashSet, VecDeque},
    sync::{Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use sha2::{Digest, Sha256};

pub(super) const NONCE_HEADER: &str = "x-fuyu-nonce";
pub(super) const TIME_HEADER: &str = "x-fuyu-time";
pub(super) const SIGNATURE_HEADER: &str = "x-fuyu-signature";
pub(super) const REPLY_SIGNATURE_HEADER: &str = "X-Fuyu-Signature";

const REQUEST_LABEL: &str = "fuyu-approval-request";
const REPLY_LABEL: &str = "fuyu-approval-response";
const MAX_SKEW_SECONDS: u64 = 300;
const REMEMBERED_NONCES: usize = 4096;
const BLOCK_BYTES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ReplyKey {
    pub key: String,
    pub nonce: String,
    pub request_hash: String,
}

impl ReplyKey {
    pub fn sign(&self, reply_body: &str) -> String {
        reply_signature(&self.key, &self.nonce, &self.request_hash, &body_hash(reply_body.as_bytes()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rejection {
    Malformed,
    Stale,
    WrongSignature,
    Replayed,
}

#[derive(Default)]
pub(super) struct SeenNonces(Mutex<(VecDeque<String>, HashSet<String>)>);

impl SeenNonces {
    pub fn first_use(&self, nonce: &str) -> bool {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (order, seen) = &mut *guard;
        if !seen.insert(nonce.to_string()) {
            return false;
        }
        order.push_back(nonce.to_string());
        while order.len() > REMEMBERED_NONCES {
            if let Some(old) = order.pop_front() {
                seen.remove(&old);
            }
        }
        true
    }
}

pub(crate) fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0u8; BLOCK_BYTES];
    if key.len() > BLOCK_BYTES {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let pad = |byte: u8| block.map(|value| value ^ byte);
    let inner = Sha256::new().chain_update(pad(0x36)).chain_update(message).finalize();
    Sha256::new().chain_update(pad(0x5c)).chain_update(inner).finalize().into()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn body_hash(body: &[u8]) -> String {
    hex(&Sha256::digest(body))
}

pub(crate) fn request_signature(key: &str, nonce: &str, time: &str, path: &str, body: &[u8]) -> String {
    let message = format!("{REQUEST_LABEL}\n{nonce}\n{time}\n{path}\n{}", body_hash(body));
    hex(&hmac_sha256(key.as_bytes(), message.as_bytes()))
}

pub(crate) fn reply_signature(key: &str, nonce: &str, request_hash: &str, reply_hash: &str) -> String {
    let message = format!("{REPLY_LABEL}\n{nonce}\n{request_hash}\n{reply_hash}");
    hex(&hmac_sha256(key.as_bytes(), message.as_bytes()))
}

pub(super) fn valid_nonce(nonce: &str) -> bool {
    (16..=128).contains(&nonce.len()) && nonce.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(super) struct SignedRequest<'a> {
    pub nonce: &'a str,
    pub time: &'a str,
    pub signature: &'a str,
    pub path: &'a str,
    pub body: &'a [u8],
}

pub(super) fn verify(request: &SignedRequest<'_>, key: &str, now: u64, seen: &SeenNonces) -> Result<(), Rejection> {
    if !valid_nonce(request.nonce) {
        return Err(Rejection::Malformed);
    }
    let time = request.time.parse::<u64>().map_err(|_| Rejection::Malformed)?;
    let wanted = request_signature(key, request.nonce, request.time, request.path, request.body);
    if !same_secret(request.signature.trim().to_ascii_lowercase().as_bytes(), wanted.as_bytes()) {
        return Err(Rejection::WrongSignature);
    }
    if now.abs_diff(time) > MAX_SKEW_SECONDS {
        return Err(Rejection::Stale);
    }
    if !seen.first_use(&request.nonce.to_ascii_lowercase()) {
        return Err(Rejection::Replayed);
    }
    Ok(())
}

pub(super) fn same_secret(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub(crate) fn unix_seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0)
}

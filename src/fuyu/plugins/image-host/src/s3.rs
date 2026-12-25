use std::collections::BTreeMap;
use std::fmt;

use sha2::{Digest, Sha256};

const ALGORITHM: &str = "AWS4-HMAC-SHA256";
const HEX_UPPER: &[u8; 16] = b"0123456789ABCDEF";
const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";

#[derive(Clone, PartialEq, Eq)]
pub struct SigningKeys {
    pub access_key_id: String,
    pub secret_access_key: String,
}

impl fmt::Debug for SigningKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SigningKeys").finish_non_exhaustive()
    }
}

pub struct SignInput<'a> {
    pub method: &'a str,
    pub host: &'a str,
    pub path: &'a str,
    pub query: &'a [(String, String)],
    pub headers: Vec<(String, String)>,
    pub payload_hash: &'a str,
    pub keys: &'a SigningKeys,
    pub region: &'a str,
    pub now_ms: u64,
    pub service: &'a str,
}

pub fn encode_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for byte in segment.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(*byte as char);
        } else {
            out.push('%');
            out.push(HEX_UPPER[(byte >> 4) as usize] as char);
            out.push(HEX_UPPER[(byte & 0x0f) as usize] as char);
        }
    }
    out
}

pub fn encode_key(key: &str) -> String {
    key.split('/').map(encode_segment).collect::<Vec<_>>().join("/")
}

pub fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX_LOWER[(byte >> 4) as usize] as char);
        out.push(HEX_LOWER[(byte & 0x0f) as usize] as char);
    }
    out
}

pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    hex_lower(&digest)
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        let hashed = Sha256::digest(key);
        block[..32].copy_from_slice(&hashed);
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for ((ip, op), b) in ipad.iter_mut().zip(opad.iter_mut()).zip(block) {
        *ip ^= b;
        *op ^= b;
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    outer.finalize().into()
}

pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    (y, m as u32, d as u32)
}

pub fn parts_of_ms(ms: u64) -> (i64, u32, u32, u32, u32, u32) {
    let secs = (ms / 1_000) as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400) as u32;
    let (year, month, day) = civil_from_days(days);
    (year, month, day, rem / 3_600, (rem % 3_600) / 60, rem % 60)
}

pub fn amz_date(now_ms: u64) -> String {
    let (year, month, day, hour, minute, second) = parts_of_ms(now_ms);
    format!("{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}Z")
}

fn canonical_query(query: &[(String, String)]) -> String {
    let mut pairs: Vec<(String, String)> = query
        .iter()
        .map(|(name, value)| (encode_segment(name), encode_segment(value)))
        .collect();
    pairs.sort();
    pairs
        .into_iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join("&")
}

fn normalize_header_value(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn sign_request(input: &SignInput<'_>) -> BTreeMap<String, String> {
    let stamp = amz_date(input.now_ms);
    let day = &stamp[..8];
    let service = if input.service.is_empty() { "s3" } else { input.service };

    let mut own = BTreeMap::new();
    for (name, value) in &input.headers {
        own.insert(name.to_ascii_lowercase(), value.clone());
    }
    own.insert("x-amz-content-sha256".to_owned(), input.payload_hash.to_owned());
    own.insert("x-amz-date".to_owned(), stamp.clone());

    let mut signed_values = own.clone();
    signed_values.insert("host".to_owned(), input.host.to_owned());

    let mut canonical_headers = String::new();
    let mut signed_names = Vec::with_capacity(signed_values.len());
    for (name, value) in &signed_values {
        canonical_headers.push_str(name);
        canonical_headers.push(':');
        canonical_headers.push_str(&normalize_header_value(value));
        canonical_headers.push('\n');
        signed_names.push(name.as_str());
    }
    let signed_headers = signed_names.join(";");
    let path = if input.path.is_empty() { "/" } else { input.path };
    let canonical = format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        input.method,
        path,
        canonical_query(input.query),
        canonical_headers,
        signed_headers,
        input.payload_hash
    );
    let scope = format!("{day}/{}/{service}/aws4_request", input.region);
    let to_sign = format!("{ALGORITHM}\n{stamp}\n{scope}\n{}", sha256_hex(canonical.as_bytes()));

    let first_key = format!("AWS4{}", input.keys.secret_access_key);
    let k_date = hmac_sha256(first_key.as_bytes(), day.as_bytes());
    let k_region = hmac_sha256(&k_date, input.region.as_bytes());
    let k_service = hmac_sha256(&k_region, service.as_bytes());
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let signature = hex_lower(&hmac_sha256(&k_signing, to_sign.as_bytes()));

    own.insert(
        "authorization".to_owned(),
        format!(
            "{ALGORITHM} Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
            input.keys.access_key_id
        ),
    );
    own
}

pub fn error_code_of(body: &str) -> Option<String> {
    let start = body.find("<Code>")? + "<Code>".len();
    let rest = &body[start..];
    let end = rest.find('<')?;
    if !rest[end..].starts_with("</Code>") {
        return None;
    }
    let inner = &rest[..end];
    if inner.is_empty() || inner.chars().count() > 80 {
        return None;
    }
    let trimmed = inner.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

pub fn random_hex6(fallback_seed: u64) -> String {
    let mut bytes = [0u8; 3];
    if getrandom::fill(&mut bytes).is_err() {
        let mixed = fallback_seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        bytes = [(mixed >> 40) as u8, (mixed >> 24) as u8, (mixed >> 8) as u8];
    }
    hex_lower(&bytes)
}

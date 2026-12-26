use base64::Engine;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const FRAME_ALG: &str = "aes-256-gcm";
pub const HELLO_ALG: &str = "ecdh-p256-aes256gcm";
pub const TO_DESKTOP: u32 = 1;
pub const TO_MOBILE: u32 = 2;
pub const MAX_SEQ: u64 = (1 << 53) - 1;

const URL: GeneralPurpose = GeneralPurpose::new(
    &base64::alphabet::URL_SAFE,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_allow_trailing_bits(true)
        .with_decode_padding_mode(DecodePaddingMode::RequireNone),
);

pub fn b64(bytes: &[u8]) -> String {
    URL.encode(bytes)
}

pub fn unb64(text: &str) -> Option<Vec<u8>> {
    let clean: String = text
        .trim_end_matches('=')
        .chars()
        .map(|letter| match letter {
            '+' => '-',
            '/' => '_',
            other => other,
        })
        .collect();
    URL.decode(clean).ok()
}

pub fn encode_json(value: &impl Serialize) -> String {
    b64(&serde_json::to_vec(value).unwrap_or_default())
}

pub fn decode_json<T: DeserializeOwned>(text: &str) -> Option<T> {
    read_json(&unb64(text)?)
}

pub fn read_json<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    serde_json::from_str(std::str::from_utf8(bytes).ok()?).ok()
}

pub fn sha256(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
}

pub fn sha256_bytes(parts: &[&[u8]]) -> [u8; 32] {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update(part);
    }
    hash.finalize().into()
}

pub fn same_text(left: &str, right: &str) -> bool {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    let mut diff = u8::from(left.len() != right.len());
    for at in 0..left.len().max(right.len()) {
        diff |= left.get(at).copied().unwrap_or(0) ^ right.get(at).copied().unwrap_or(0);
    }
    std::hint::black_box(diff) == 0
}

pub fn is_id(text: &str) -> bool {
    (8..=128).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

pub fn cut(text: &str, units: usize) -> String {
    let mut left = units;
    text.chars()
        .take_while(|letter| {
            let wide = letter.len_utf16();
            let fits = wide <= left;
            left = if fits { left - wide } else { 0 };
            fits
        })
        .collect()
}

pub fn frame_iv(direction: u32, seq: u64) -> [u8; 12] {
    let mut iv = [0; 12];
    iv[..4].copy_from_slice(&direction.to_be_bytes());
    iv[4..].copy_from_slice(&seq.to_be_bytes());
    iv
}

pub fn fingerprint(public: &[u8]) -> String {
    let digest = sha256_bytes(&[public]);
    let hex: Vec<String> = digest[..10].chunks(2).map(|pair| format!("{:02X}{:02X}", pair[0], pair[1])).collect();
    hex.join("-")
}

pub fn is_public(bytes: &[u8]) -> bool {
    bytes.len() == 65 && bytes[0] == 4
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub alg: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
    pub iv: String,
    pub data: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aad: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(default, skip_serializing)]
    pub from: Option<String>,
}

impl Envelope {
    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn header(&self) -> Option<Header> {
        let header: Header = decode_json(self.aad.as_deref()?)?;
        (header.v == 1).then_some(header)
    }

    pub fn is_hello(&self) -> bool {
        self.header().is_some_and(|header| header.k == "hello")
    }

    pub fn frame_seq(&self, direction: u32) -> Option<u64> {
        let seq = self.seq.filter(|seq| *seq <= MAX_SEQ)?;
        (self.iv == b64(&frame_iv(direction, seq))).then_some(seq)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Header {
    pub v: u32,
    pub k: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub e: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub d: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub n: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_reads_what_older_phones_write() {
        assert_eq!(b64(&[251, 255, 254]), "-__-");
        assert_eq!(unb64("+//+"), Some(vec![251, 255, 254]));
        assert_eq!(unb64("QQ=="), Some(vec![65]));
        assert_eq!(unb64("QR"), Some(vec![65]));
        assert_eq!(unb64("Q"), None);
        assert_eq!(unb64("Q*"), None);
    }

    #[test]
    fn a_nonce_holds_the_direction_and_the_number() {
        assert_eq!(frame_iv(2, 258), [0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 1, 2]);
        let mut frame = Envelope { seq: Some(258), iv: b64(&frame_iv(2, 258)), ..Envelope::default() };
        assert_eq!(frame.frame_seq(2), Some(258));
        assert_eq!(frame.frame_seq(1), None);
        frame.seq = Some(259);
        assert_eq!(frame.frame_seq(2), None);
        let far = MAX_SEQ + 1;
        assert_eq!(Envelope { seq: Some(far), iv: b64(&frame_iv(2, far)), ..Envelope::default() }.frame_seq(2), None);
    }

    #[test]
    fn text_is_compared_whole() {
        assert!(same_text("abc", "abc"));
        assert!(!same_text("abc", "abd"));
        assert!(!same_text("abc", "abc\0"));
        assert!(!same_text("", "a"));
        assert!(same_text("", ""));
    }

    #[test]
    fn names_are_cut_like_the_phone_does() {
        assert_eq!(cut("abc", 2), "ab");
        assert_eq!(cut("a\u{1F600}b", 2), "a");
        assert_eq!(cut("a\u{1F600}b", 3), "a\u{1F600}");
    }
}

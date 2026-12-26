use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::wire::{b64, encode_json, is_id, same_text, sha256, unb64};

pub const TOKEN_MS: u64 = 5 * 60 * 1000;
pub const PAIR_PROTOCOL: u32 = 2;
pub const REVEAL_MS: u64 = 15_000;
pub const WINDOW_MS: u64 = 120_000;
pub const ANSWER_MS: u64 = 60_000;

const PREFIX: &str = "fuyu-pair:1:";
const MAX_TOKENS: usize = 4;
const BACKOFF_MS: [u64; 3] = [15_000, 300_000, 900_000];
const DRAWS: [(u64, usize); 2] = [(60_000, 5), (3_600_000, 20)];
const MAX_DENIALS: usize = 256;
const DENIAL_RESET_MS: u64 = 30 * 60_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tokens {
    held: VecDeque<(String, u64)>,
}

impl Tokens {
    pub fn make(&mut self, now_ms: u64) -> Option<(String, u64)> {
        self.prune(now_ms);
        while self.held.len() >= MAX_TOKENS {
            self.held.pop_front();
        }
        let mut bytes = [0; 24];
        getrandom::fill(&mut bytes).ok()?;
        let token = b64(&bytes);
        let until = now_ms + TOKEN_MS;
        self.held.push_back((digest(&token), until));
        Some((token, until))
    }

    pub fn take(&mut self, token: &str, now_ms: u64) -> bool {
        self.prune(now_ms);
        let asked = digest(token);
        let at = self.held.iter().position(|(held, _)| same_text(held, &asked));
        at.and_then(|at| self.held.remove(at)).is_some()
    }

    pub fn clear(&mut self) {
        self.held.clear();
    }

    pub fn waiting(&self, now_ms: u64) -> bool {
        self.held.iter().any(|(_, until)| *until > now_ms)
    }

    fn prune(&mut self, now_ms: u64) {
        self.held.retain(|(_, until)| *until > now_ms);
    }
}

fn digest(token: &str) -> String {
    b64(&sha256(token))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Relayed {
    pub url: String,
    pub room: String,
    #[serde(rename = "accessCode", default, skip_serializing_if = "Option::is_none")]
    pub access_code: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Endpoints {
    pub lan: Vec<String>,
    pub tailscale: Vec<String>,
    pub relay: Option<Relayed>,
}

impl Endpoints {
    pub fn is_unreachable(&self) -> bool {
        self.lan.is_empty() && self.tailscale.is_empty()
    }
}

#[derive(Serialize)]
struct Code<'a> {
    v: u32,
    id: &'a str,
    pk: &'a str,
    nm: &'a str,
    lan: &'a [String],
    ts: &'a [String],
    tk: &'a str,
    exp: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    rl: Option<CodeRelay<'a>>,
}

#[derive(Serialize)]
struct CodeRelay<'a> {
    u: &'a str,
    r: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    a: Option<&'a str>,
}

pub struct Desktop<'a> {
    pub id: &'a str,
    pub public: &'a str,
    pub name: &'a str,
}

pub fn code(desktop: &Desktop, endpoints: &Endpoints, token: &str, until: u64) -> String {
    let relay = endpoints.relay.as_ref().map(|relay| CodeRelay {
        u: &relay.url,
        r: &relay.room,
        a: relay.access_code.as_deref().filter(|code| !code.is_empty()),
    });
    let code = Code {
        v: 1,
        id: desktop.id,
        pk: desktop.public,
        nm: desktop.name,
        lan: &endpoints.lan,
        ts: &endpoints.tailscale,
        tk: token,
        exp: until,
        rl: relay,
    };
    format!("{PREFIX}{}", encode_json(&code))
}

pub fn pair_nonce() -> Option<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).ok()?;
    Some(b64(&bytes))
}

pub fn is_commit(text: &str) -> bool {
    text.len() == 43 && is_id(text)
}

pub fn commit(role: &str, public: &str, nonce: &str) -> String {
    b64(&sha256(&format!("fuyu-pair-commit/2|{role}|{public}|{nonce}")))
}

pub fn commit_holds(public: &str, nonce: &str, promised: &str) -> bool {
    let whole = is_commit(nonce) && unb64(nonce).is_some_and(|bytes| bytes.len() == 32);
    whole && is_commit(promised) && same_text(&commit("phone", public, nonce), promised)
}

pub fn check_code(desktop: &str, phone: &str, phone_nonce: &str, desktop_nonce: &str) -> String {
    let digest = sha256(&format!("fuyu-pair-sas/2|{desktop}|{phone}|{phone_nonce}|{desktop_nonce}"));
    let value = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
    format!("{:06}", value % 1_000_000)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Denial {
    pub key: String,
    pub count: u32,
    pub until: u64,
    pub at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    pub denials: VecDeque<Denial>,
    pub draws: VecDeque<u64>,
}

pub fn sources(from: &str, device: &str) -> Vec<String> {
    let mut keys = Vec::new();
    if !from.is_empty() {
        keys.push(format!("ip:{from}"));
    }
    if !device.is_empty() {
        keys.push(format!("dev:{device}"));
    }
    keys
}

impl Limits {
    pub fn prune(&mut self, now_ms: u64) {
        self.denials.retain(|one| now_ms.saturating_sub(one.at) < DENIAL_RESET_MS || one.until > now_ms);
    }

    pub fn cooling(&mut self, keys: &[String], now_ms: u64) -> bool {
        self.prune(now_ms);
        self.denials.iter().any(|one| one.until > now_ms && keys.contains(&one.key))
    }

    pub fn deny(&mut self, keys: &[String], now_ms: u64) {
        self.prune(now_ms);
        for key in keys {
            let before = self.denials.iter().position(|one| one.key == *key).and_then(|at| self.denials.remove(at));
            let count = before.map_or(0, |one| one.count) + 1;
            let step = (count as usize - 1).min(BACKOFF_MS.len() - 1);
            while self.denials.len() >= MAX_DENIALS {
                self.denials.pop_front();
            }
            self.denials.push_back(Denial { key: key.clone(), count, until: now_ms + BACKOFF_MS[step], at: now_ms });
        }
    }

    pub fn forgive(&mut self, keys: &[String]) {
        self.denials.retain(|one| !keys.contains(&one.key));
    }

    pub fn drawn_out(&mut self, now_ms: u64) -> bool {
        self.draws.retain(|at| now_ms.saturating_sub(*at) < DRAWS[1].0);
        DRAWS.iter().any(|(window, most)| self.draws.iter().filter(|at| now_ms.saturating_sub(**at) < *window).count() >= *most)
    }

    pub fn draw(&mut self, now_ms: u64) {
        self.draws.push_back(now_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_works_once_and_only_in_time() {
        let mut tokens = Tokens::default();
        let (token, until) = tokens.make(1_000).unwrap();
        assert_eq!(until, 1_000 + TOKEN_MS);
        assert_eq!(unb64(&token).unwrap().len(), 24);
        assert!(!tokens.take("other", 1_000));
        assert!(tokens.take(&token, 1_000));
        assert!(!tokens.take(&token, 1_000));
        let (late, until) = tokens.make(1_000).unwrap();
        assert!(!tokens.take(&late, until));
    }

    #[test]
    fn only_four_tokens_wait_and_none_is_kept_in_the_clear() {
        let mut tokens = Tokens::default();
        let made: Vec<String> = (0..5).map(|_| tokens.make(0).unwrap().0).collect();
        let kept = serde_json::to_string(&tokens).unwrap();
        assert!(made.iter().all(|token| !kept.contains(token)));
        assert!(!tokens.take(&made[0], 0));
        assert!(tokens.take(&made[1], 0));
        assert!(tokens.waiting(0));
        tokens.clear();
        assert!(!tokens.take(&made[4], 0) && !tokens.waiting(0));
    }

    #[test]
    fn refusals_wait_longer_each_time_and_are_forgotten_after_half_an_hour() {
        let mut limits = Limits::default();
        let keys = sources("192.168.1.9", "phone-0001");
        for wait in [15_000, 300_000, 900_000, 900_000] {
            limits.deny(&keys, 0);
            assert!(limits.cooling(&keys[..1], wait - 1));
            assert!(limits.cooling(&keys[1..], wait - 1));
            let mut later = limits.clone();
            assert!(!later.cooling(&keys, wait));
        }
        limits.prune(DENIAL_RESET_MS);
        assert!(limits.denials.is_empty());
        limits.deny(&keys, 0);
        limits.forgive(&keys);
        assert!(!limits.cooling(&keys, 1));
    }

    #[test]
    fn at_most_256_refusals_are_remembered() {
        let mut limits = Limits::default();
        for n in 0..300 {
            limits.deny(&[format!("ip:{n}")], 0);
        }
        assert_eq!(limits.denials.len(), MAX_DENIALS);
        assert_eq!(limits.denials[0].key, "ip:44");
    }

    #[test]
    fn numbers_are_drawn_five_a_minute_and_twenty_an_hour() {
        let mut limits = Limits::default();
        let mut now = 0;
        for _ in 0..4 {
            for _ in 0..5 {
                assert!(!limits.drawn_out(now));
                limits.draw(now);
            }
            assert!(limits.drawn_out(now + 59_999));
            now += 60_000;
        }
        assert!(limits.drawn_out(now));
        assert!(!limits.drawn_out(3_600_000));
    }
}

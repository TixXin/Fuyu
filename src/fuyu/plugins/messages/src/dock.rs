use serde::{Deserialize, Serialize};

const SETTLE_MS: i64 = 3 * 60_000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dock {
    known: Option<u32>,
    away: bool,
    back_at: Option<i64>,
}

impl Dock {
    pub fn out_of_sight(&mut self) {
        self.away = true;
        self.back_at = None;
    }

    pub fn cleared(&mut self, now_ms: i64) {
        if self.away {
            self.back_at.get_or_insert(now_ms);
        } else {
            self.known = Some(0);
        }
    }

    pub fn has_count(&self) -> bool {
        !self.away && self.known.is_some_and(|known| known > 0)
    }

    pub fn grew_to(&mut self, unread: u32, now_ms: i64) -> bool {
        let stayed_clear = self.away
            && self
                .back_at
                .is_some_and(|at| now_ms.saturating_sub(at) >= SETTLE_MS);
        let before = if stayed_clear { Some(0) } else { self.known };
        *self = Self {
            known: Some(unread),
            away: false,
            back_at: None,
        };
        before.is_some_and(|before| unread > before)
    }
}

pub fn unread_of(text: &str) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    Some(digits.parse::<u32>().unwrap_or(1).max(1))
}

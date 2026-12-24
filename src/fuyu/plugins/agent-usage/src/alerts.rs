use std::collections::{BTreeMap, BTreeSet};

use fuyu_contracts_ai::usage::{ResetCredit, Usage, Window};
use serde::{Deserialize, Serialize};

pub const STALE: i64 = 15 * 60_000;
const CONFIRM: i64 = 60_000;
const DROP: f64 = 30.0;
const EARLY_MIN_USED: f64 = 20.0;
const EARLY_MAX_LEFT: f64 = 5.0;
const EARLY_MIN_AHEAD: i64 = 30 * 60_000;
const ADVANCE: i64 = 60_000;
const BUCKETS: [i64; 3] = [1, 24, 72];
const REMEMBERED: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Low(u32),
    Reset,
    Expiring(i64),
}

#[derive(Debug, Clone)]
pub struct Alert {
    pub agent: String,
    pub window: String,
    pub kind: Kind,
}

impl Alert {
    pub fn id(&self) -> String {
        let kind = match self.kind {
            Kind::Low(_) => "low",
            Kind::Reset => "reset",
            Kind::Expiring(_) => "credit",
        };
        format!("agent-quota:{kind}:{}:{}", self.agent, self.window)
    }
}

#[derive(Debug, Clone, Copy)]
struct Reading {
    used: f64,
    resets_at: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Watch {
    fired: Vec<String>,
    #[serde(skip)]
    seen: BTreeSet<String>,
    #[serde(skip)]
    reached: BTreeSet<String>,
    #[serde(skip)]
    before: BTreeMap<String, Reading>,
    #[serde(skip)]
    pending: BTreeMap<String, i64>,
}

fn entries(usage: &Usage) -> impl Iterator<Item = (&str, &Window)> {
    let main = [
        ("fiveHour", &usage.five_hour),
        ("sevenDay", &usage.seven_day),
    ];
    let main = main
        .into_iter()
        .filter_map(|(key, window)| Some((key, window.as_ref()?)));
    main.chain(
        usage
            .models
            .iter()
            .filter(|window| !window.name.is_empty())
            .map(|window| (window.name.as_str(), window)),
    )
}

pub fn stale(usage: &Usage, now: i64) -> bool {
    usage.updated_ms.is_some_and(|at| now - at > STALE)
}

impl Watch {
    pub fn check(&mut self, usages: &[(&str, &Usage)], percent: u32, now: i64) -> Vec<Alert> {
        let mut alerts = Vec::new();
        for &(agent, usage) in usages.iter().filter(|(_, usage)| !stale(usage, now)) {
            for (window, limit) in entries(usage) {
                let key = format!("{agent}:{window}");
                let alert = |kind| Alert {
                    agent: agent.to_owned(),
                    window: window.to_owned(),
                    kind,
                };
                if percent > 0 {
                    let threshold = f64::from(percent);
                    let first = self.seen.insert(key.clone());
                    if !self.reached.contains(&key) && limit.used >= threshold {
                        self.reached.insert(key.clone());
                        if !first {
                            alerts.push(alert(Kind::Low(limit.used.round() as u32)));
                        }
                    } else if self.reached.contains(&key)
                        && limit.used <= (threshold - DROP).max(0.0)
                    {
                        self.reached.remove(&key);
                        alerts.push(alert(Kind::Reset));
                    }
                }
                if self.early(&key, limit, now)
                    && percent > 0
                    && !alerts.iter().any(|known| {
                        known.agent == agent && known.window == window && known.kind == Kind::Reset
                    })
                {
                    alerts.push(alert(Kind::Reset));
                }
            }
        }
        alerts
    }

    fn early(&mut self, key: &str, limit: &Window, now: i64) -> bool {
        let reading = Reading {
            used: limit.used,
            resets_at: limit.resets_at_ms,
        };
        let before = self.before.insert(key.to_owned(), reading);
        if let Some(&detected) = self.pending.get(key) {
            if limit.used > EARLY_MAX_LEFT {
                self.pending.remove(key);
            } else if now - detected >= CONFIRM {
                self.pending.remove(key);
                return true;
            }
            return false;
        }
        let Some(before) = before else { return false };
        let dropped = before.used >= EARLY_MIN_USED
            && limit.used <= EARLY_MAX_LEFT
            && before.resets_at.is_some_and(|earlier| {
                earlier - now > EARLY_MIN_AHEAD
                    && limit
                        .resets_at_ms
                        .is_none_or(|next| next > earlier + ADVANCE)
            });
        if dropped {
            self.pending.insert(key.to_owned(), now);
        }
        false
    }

    pub fn expiring(&mut self, agent: &str, credits: &[ResetCredit], now: i64) -> Vec<Alert> {
        let mut alerts = Vec::new();
        for credit in credits.iter().filter(|credit| credit.remaining > 0) {
            let Some(left) = credit
                .expires_at_ms
                .map(|at| at - now)
                .filter(|left| *left > 0)
            else {
                continue;
            };
            let Some(bucket) = BUCKETS.into_iter().find(|hours| left <= hours * 3_600_000) else {
                continue;
            };
            let key = |hours: i64| format!("{agent}:{}:{hours}h", credit.id);
            if self.fired.contains(&key(bucket)) {
                continue;
            }
            for hours in BUCKETS.into_iter().filter(|hours| *hours >= bucket) {
                if !self.fired.contains(&key(hours)) {
                    self.fired.push(key(hours));
                }
            }
            alerts.push(Alert {
                agent: agent.to_owned(),
                window: credit.id.clone(),
                kind: Kind::Expiring(left),
            });
        }
        let excess = self.fired.len().saturating_sub(REMEMBERED);
        self.fired.drain(..excess);
        alerts
    }
}

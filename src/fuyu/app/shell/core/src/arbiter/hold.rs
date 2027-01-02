use std::collections::BTreeMap;

use super::{
    attention::{GAP_MS, Refused},
    lane::Lane,
    limits::Part,
};

pub const RUN_MS: f64 = 5.0 * 60_000.0;
pub const REST_MS: f64 = 120_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    since: f64,
    until: f64,
    most: f64,
    capped_from: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Stay {
    held: Option<Held>,
    spent: f64,
    ended: Option<f64>,
}

impl Stay {
    fn settle(&mut self, now: f64) {
        if let Some(held) = self.held.take_if(|held| held.until <= now) {
            let end = held.capped_from.map_or(held.until, |was| was.min(now));
            self.spent += (end - held.since).min(RUN_MS);
            self.ended = Some(end);
        } else if let Some(held) = &mut self.held
            && held.most.is_finite()
        {
            held.capped_from = None;
        }
    }

    fn stop(&mut self, now: f64) {
        self.settle(now);
        if let Some(held) = &mut self.held {
            held.capped_from = None;
            held.until = now;
        }
        self.settle(now);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stays {
    by_plugin: BTreeMap<String, Stay>,
    tucked_at: Option<f64>,
    rest_ms: f64,
}

impl Default for Stays {
    fn default() -> Self {
        Self {
            by_plugin: BTreeMap::new(),
            tucked_at: None,
            rest_ms: REST_MS,
        }
    }
}

impl Stays {
    pub fn set_rest(&mut self, idle_tuck_ms: Option<f64>) {
        self.rest_ms = idle_tuck_ms.unwrap_or(REST_MS);
    }

    pub fn idle_tucked(&mut self, now: f64) {
        self.tucked_at = Some(now);
    }

    pub fn ask(
        &mut self,
        plugin: &str,
        asked_ms: Option<f64>,
        unlimited: bool,
        now: f64,
    ) -> Result<f64, Refused> {
        let stay = self.by_plugin.entry(plugin.to_owned()).or_default();
        stay.settle(now);
        if unlimited {
            let until = asked_ms
                .filter(|asked| asked.is_finite() && *asked > 0.0)
                .map_or(f64::INFINITY, |asked| now + asked);
            stay.held = Some(Held {
                since: stay.held.map_or(now, |held| held.since),
                until,
                most: f64::INFINITY,
                capped_from: None,
            });
            return Ok(until);
        }
        let lasts = Part::Hold
            .lasts_ms(Lane::Ambient, asked_ms)
            .unwrap_or_default();
        if let Some(held) = &mut stay.held {
            let most = held.most.min(held.since + RUN_MS);
            if most <= now {
                if held.until > most {
                    held.capped_from.get_or_insert(held.until);
                }
                held.most = most;
                held.until = held.until.min(most);
                stay.settle(now);
            } else if held.until >= most && held.most.is_finite() {
                return Err(Refused::TooSoon {
                    retry_ms: most + self.rest_ms - now,
                });
            } else {
                held.capped_from = None;
                held.most = most;
                held.until = (now + lasts).min(most);
                return Ok(held.until);
            }
        }
        if let Some(ended) = stay.ended {
            if now - ended < GAP_MS {
                return Err(Refused::TooSoon {
                    retry_ms: ended + GAP_MS - now,
                });
            }
            if now - ended >= self.rest_ms || self.tucked_at.is_some_and(|at| at >= ended) {
                stay.spent = 0.0;
            } else if stay.spent >= RUN_MS {
                return Err(Refused::TooSoon {
                    retry_ms: ended + self.rest_ms - now,
                });
            }
        }
        let most = now + RUN_MS - stay.spent;
        let until = (now + lasts).min(most);
        stay.held = Some(Held {
            since: now,
            until,
            most,
            capped_from: None,
        });
        Ok(until)
    }

    pub fn enforce(&mut self, unlimited: impl Fn(&str) -> bool) {
        for (plugin, stay) in &mut self.by_plugin {
            if !unlimited(plugin)
                && let Some(held) = &mut stay.held
            {
                let most = held.most.min(held.since + RUN_MS);
                if held.until > most {
                    held.capped_from.get_or_insert(held.until);
                }
                held.most = most;
                held.until = held.until.min(most);
            }
        }
    }

    pub fn let_go(&mut self, plugin: &str, now: f64) {
        if let Some(stay) = self.by_plugin.get_mut(plugin) {
            stay.stop(now);
        }
    }

    pub fn holds(&self, now: f64) -> bool {
        self.held().any(|held| held.until > now)
    }

    pub fn due_at(&self) -> Option<f64> {
        self.held()
            .map(|held| held.until)
            .filter(|until| until.is_finite())
            .min_by(f64::total_cmp)
    }

    pub fn tick(&mut self, now: f64) {
        for stay in self.by_plugin.values_mut() {
            stay.settle(now);
        }
    }

    fn held(&self) -> impl Iterator<Item = &Held> {
        self.by_plugin
            .values()
            .filter_map(|stay| stay.held.as_ref())
    }
}

use super::lane::{Claim, Lane, Tie};

#[derive(Clone, Debug, PartialEq)]
struct Held<T> {
    plugin: String,
    lane: Lane,
    value: T,
    claimed_at: f64,
    updated_at: f64,
    until: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slot<T> {
    tie: Tie,
    held: Vec<Held<T>>,
}

impl<T> Slot<T> {
    pub fn new(tie: Tie) -> Self {
        Self {
            tie,
            held: Vec::new(),
        }
    }

    pub fn put(&mut self, plugin: &str, lane: Lane, value: T, lasts_ms: Option<f64>, now: f64) {
        let claimed_at = self
            .held
            .iter()
            .find(|held| held.plugin == plugin && held.lane == lane && !held.is_over(now))
            .map_or(now, |held| held.claimed_at);
        self.clear(plugin);
        self.held.push(Held {
            plugin: plugin.to_owned(),
            lane,
            value,
            claimed_at,
            updated_at: now,
            until: lasts_ms.map(|lasts| now + lasts),
        });
    }

    pub fn clear(&mut self, plugin: &str) {
        self.held.retain(|held| held.plugin != plugin);
    }

    pub(super) fn active(&self, plugin: &str, lane: Lane, now: f64) -> Option<&T> {
        self.held
            .iter()
            .find(|held| held.plugin == plugin && held.lane == lane && !held.is_over(now))
            .map(|held| &held.value)
    }

    pub(super) fn retain(&mut self, keep: impl Fn(&str, &T) -> bool) {
        self.held.retain(|held| keep(&held.plugin, &held.value));
    }

    pub fn sweep(&mut self, now: f64) {
        self.held.retain(|held| !held.is_over(now));
    }

    pub fn next_due(&self) -> Option<f64> {
        self.held
            .iter()
            .filter_map(|held| held.until)
            .min_by(f64::total_cmp)
    }

    pub fn winner(
        &self,
        order: &[String],
        lane_of: impl Fn(&str, Lane) -> Lane,
        now: f64,
    ) -> Option<(&str, &T)> {
        let lane = |held: &Held<T>| lane_of(&held.plugin, held.lane);
        self.held
            .iter()
            .filter(|held| !held.is_over(now))
            .min_by(|a, b| a.claim(lane(a)).compare(&b.claim(lane(b)), order, self.tie))
            .map(|held| (held.plugin.as_str(), &held.value))
    }
}

impl<T> Held<T> {
    fn claim(&self, lane: Lane) -> Claim<'_> {
        Claim {
            plugin: &self.plugin,
            lane,
            claimed_at: self.claimed_at,
            updated_at: self.updated_at,
        }
    }

    fn is_over(&self, now: f64) -> bool {
        self.until.is_some_and(|until| now >= until)
    }
}

mod pieces;
mod room;

pub use pieces::pieces;
pub use room::{FLOOR, LineSize, plan_around, plan_beside};

use crate::arbiter::{
    lane::{Claim, Lane, Tie},
    limits::Part,
};

pub const PER_PLUGIN: usize = 2;
pub const TURN_MS: f64 = 4_000.0;
pub const PATIENCE_MS: f64 = 60_000.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub key: String,
    pub plugin: String,
    pub lane: Lane,
    pub lasts_ms: Option<f64>,
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Over {
    pub key: String,
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq)]
struct Held {
    line: Line,
    appeared: f64,
    until: Option<f64>,
    owed: f64,
    turn_ends: Option<f64>,
    over: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lines {
    held: Vec<Held>,
    front: Option<String>,
}

impl Held {
    fn new(line: Line, now: f64) -> Self {
        let lasts = Part::Line.lasts_ms(line.lane, line.lasts_ms);
        Self {
            line,
            appeared: now,
            until: lasts.map(|lasts| now + lasts),
            owed: lasts.map_or(TURN_MS, |lasts| lasts.min(TURN_MS)),
            turn_ends: None,
            over: false,
        }
    }

    fn changed(self, line: Line, now: f64) -> Self {
        let next = Self::new(line, now);
        if self.over || next.line.lane > self.line.lane {
            return next;
        }
        Self {
            appeared: self.appeared,
            owed: self.owed,
            turn_ends: self.turn_ends,
            ..next
        }
    }

    fn has_turn_left(&self, now: f64) -> bool {
        self.turn_ends.map_or(self.owed > 0.0, |ends| now < ends)
    }

    fn is_over(&self, now: f64) -> bool {
        self.over
            || self.until.is_some_and(|until| {
                now >= until && (!self.has_turn_left(now) || now >= until + PATIENCE_MS)
            })
    }

    fn looked(&mut self, now: f64) -> bool {
        if self.line.lane != Lane::NeedsYou || self.is_over(now) {
            return false;
        }
        self.owed = 0.0;
        self.turn_ends = None;
        self.until = Some(self.until.map_or(now, |until| until.min(now)));
        true
    }

    fn start_turn(&mut self, now: f64) {
        self.turn_ends.get_or_insert(now + self.owed);
    }

    fn stop_turn(&mut self, now: f64) {
        if let Some(ends) = self.turn_ends.take() {
            self.owed = (ends - now).max(0.0);
        }
    }

    fn due_at(&self, now: f64) -> Option<f64> {
        let turn = self.turn_ends.filter(|ends| *ends > now);
        let end = self.until.map(|until| {
            if until > now {
                until
            } else {
                until + PATIENCE_MS
            }
        });
        turn.into_iter().chain(end).min_by(f64::total_cmp)
    }

    fn claim(&self, lane: Lane) -> Claim<'_> {
        Claim {
            plugin: &self.line.plugin,
            lane,
            claimed_at: self.appeared,
            updated_at: self.appeared,
        }
    }
}

impl Lines {
    pub fn put(&mut self, asked: impl IntoIterator<Item = Line>, now: f64) {
        let mut before = std::mem::take(&mut self.held);
        for line in asked {
            let of_plugin = |held: &&Held| held.line.plugin == line.plugin;
            if self.held.iter().filter(of_plugin).count() >= PER_PLUGIN {
                continue;
            }
            let known = before
                .iter()
                .position(|held| held.line.key == line.key && held.line.plugin == line.plugin)
                .map(|at| before.remove(at));
            self.held.push(match known {
                Some(held) if held.line.revision == line.revision => held,
                Some(held) => held.changed(line, now),
                None => Held::new(line, now),
            });
        }
        let front = self.front.take();
        self.front = front.filter(|key| self.held.iter().any(|held| held.line.key == *key));
    }

    pub fn turn(
        &mut self,
        visible: bool,
        order: &[String],
        lane_of: impl Fn(&str, Lane) -> Lane,
        now: f64,
    ) -> Vec<Over> {
        self.turn_when(|_| visible, order, lane_of, now)
    }

    pub fn turn_when(
        &mut self,
        visible: impl Fn(&Line) -> bool,
        order: &[String],
        lane_of: impl Fn(&str, Lane) -> Lane,
        now: f64,
    ) -> Vec<Over> {
        let mut ended = Vec::new();
        for held in &mut self.held {
            if !held.over && held.is_over(now) {
                held.over = true;
                held.turn_ends = None;
                ended.push(Over {
                    key: held.line.key.clone(),
                    revision: held.line.revision,
                });
            }
        }
        self.front = self.choose(order, lane_of, now);
        for held in &mut self.held {
            if self.front.as_ref() == Some(&held.line.key) && visible(&held.line) {
                held.start_turn(now);
            } else {
                held.stop_turn(now);
            }
        }
        ended
    }

    fn choose(
        &self,
        order: &[String],
        lane_of: impl Fn(&str, Lane) -> Lane,
        now: f64,
    ) -> Option<String> {
        let claim = |held: &'_ Held| lane_of(&held.line.plugin, held.line.lane);
        let first = self.held.iter().filter(|held| !held.over).min_by(|a, b| {
            let (left, right) = (a.claim(claim(a)), b.claim(claim(b)));
            left.compare(&right, order, Tie::NewestFirst)
        })?;
        let rank = |held: &Held| held.claim(claim(held)).rank(order);
        let current = self.held.iter().find(|held| {
            !held.over && held.turn_ends.is_some_and(|ends| now < ends) && rank(held) == rank(first)
        });
        Some(current.unwrap_or(first).line.key.clone())
    }

    pub fn front(&self) -> Option<&str> {
        self.front.as_deref()
    }

    pub fn looked(&mut self, now: f64) {
        let mut urgent = self.held.iter_mut().filter(|held| {
            held.line.lane == Lane::NeedsYou && !held.is_over(now)
        });
        if let Some(held) = urgent.next() && urgent.next().is_none() && held.turn_ends.is_some() {
            held.looked(now);
        }
    }

    pub fn looked_at(&mut self, plugin: &str, key: &str, revision: u64, now: f64) -> bool {
        self.held
            .iter_mut()
            .find(|held| {
                held.line.key == key && held.line.plugin == plugin && held.line.revision == revision
            })
            .is_some_and(|held| held.looked(now))
    }

    pub fn due_at(&self, now: f64) -> Option<f64> {
        self.held
            .iter()
            .filter(|held| !held.over)
            .filter_map(|held| held.due_at(now))
            .min_by(f64::total_cmp)
    }
}

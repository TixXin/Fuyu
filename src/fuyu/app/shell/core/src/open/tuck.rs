#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TuckedBy {
    Idle,
    User,
    Rule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TuckEvent {
    Tuck(TuckedBy),
    PeekEnded,
    Shown,
}

pub fn tucked_by(before: Option<TuckedBy>, event: TuckEvent) -> Option<TuckedBy> {
    match event {
        TuckEvent::Tuck(by) => Some(by),
        TuckEvent::PeekEnded => before,
        TuckEvent::Shown => None,
    }
}

pub fn comes_back_for_hold(tucked_by: Option<TuckedBy>, held: bool, tucks_when_idle: bool) -> bool {
    tucked_by == Some(TuckedBy::Idle) && held && tucks_when_idle
}

pub const OUT_BEFORE_OPEN_MS: f64 = 320.0;
pub const RETRACT_MS: f64 = 300.0;
pub const RULE_RETRACT_MS: f64 = 600.0;
const RETRACT_AGAIN_MS: f64 = 200.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reach {
    pub out_ms: f64,
    pub open_ms: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TuckMove {
    Out,
    Open,
    In,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tuck {
    tucked: bool,
    by: Option<TuckedBy>,
    back_after: Option<f64>,
    hovering: bool,
    due: Option<(f64, TuckMove)>,
}

impl Tuck {
    pub fn is_tucked(&self) -> bool {
        self.tucked
    }

    pub fn is_peeking(&self) -> bool {
        !self.tucked && self.back_after.is_some()
    }

    pub fn by(&self) -> Option<TuckedBy> {
        self.by
    }

    pub fn due_at(&self) -> Option<f64> {
        self.due.map(|(at, _)| at)
    }

    pub fn tuck(&mut self, by: TuckedBy, back_after: Option<f64>) {
        *self = Self {
            tucked: true,
            by: tucked_by(self.by, TuckEvent::Tuck(by)),
            back_after,
            hovering: self.hovering,
            due: None,
        };
    }

    pub fn show(&mut self) -> bool {
        let was_away = self.tucked || self.back_after.is_some();
        *self = Self {
            hovering: self.hovering,
            by: tucked_by(self.by, TuckEvent::Shown),
            ..Self::default()
        };
        was_away
    }

    pub fn opened_by_hover(&mut self) {
        self.due = None;
        if self.by == Some(TuckedBy::Rule) {
            self.show();
        }
    }

    pub fn closed(&mut self, now: f64) {
        self.wait_to_retract(now);
    }

    pub fn hover(&mut self, inside: bool, reach: Reach, now: f64) {
        if inside == self.hovering {
            return;
        }
        self.hovering = inside;
        self.due = None;
        match (inside, self.tucked) {
            (true, true) => self.due = Some((now + reach.out_ms.max(0.0), TuckMove::Out)),
            (true, false) if self.is_peeking() => self.wait_to_open(reach, now),
            (false, false) => self.wait_to_retract(now),
            _ => {}
        }
    }

    pub fn moved(&mut self, reach: Reach, now: f64) {
        if self.tucked && self.hovering && self.due.is_none() {
            self.due = Some((now + reach.out_ms.max(0.0), TuckMove::Out));
        }
    }

    fn wait_to_open(&mut self, reach: Reach, now: f64) {
        self.due = reach
            .open_ms
            .map(|wait| (now + wait.max(OUT_BEFORE_OPEN_MS), TuckMove::Open));
    }

    fn wait_to_retract(&mut self, now: f64) {
        self.due = self
            .back_after
            .filter(|_| !self.tucked && !self.hovering)
            .map(|wait| (now + wait, TuckMove::In));
    }

    pub fn tick(&mut self, reach: Reach, busy: bool, now: f64) -> Option<TuckMove> {
        let (_, step) = self.due.take_if(|(at, _)| now >= *at)?;
        match step {
            TuckMove::Out => {
                self.tucked = false;
                self.wait_to_open(reach, now);
            }
            TuckMove::Open => {}
            TuckMove::In if busy => {
                let again = self.back_after.unwrap_or(RETRACT_MS).max(RETRACT_AGAIN_MS);
                self.due = Some((now + again, TuckMove::In));
                return None;
            }
            TuckMove::In => {
                self.tucked = true;
                self.by = tucked_by(self.by, TuckEvent::PeekEnded);
            }
        }
        Some(step)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Idle {
    since: Option<f64>,
    after: f64,
    view: String,
}

impl Idle {
    pub fn watch(&mut self, after: Option<f64>, view: &str, now: f64) {
        let Some(after) = after else {
            self.since = None;
            return;
        };
        if self.since.is_none() || self.after != after || self.view != view {
            *self = Self {
                since: Some(now),
                after,
                view: view.to_owned(),
            };
        }
    }

    pub fn touched(&mut self, now: f64) {
        if let Some(since) = &mut self.since {
            *since = now;
        }
    }

    pub fn due_at(&self) -> Option<f64> {
        self.since.map(|since| since + self.after)
    }

    pub fn tick(&mut self, busy: bool, now: f64) -> bool {
        if self.due_at().is_none_or(|due| now < due) {
            return false;
        }
        self.since = busy.then_some(now);
        !busy
    }
}

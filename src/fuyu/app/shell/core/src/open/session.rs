use super::collapse::Trigger;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenedBy {
    Hover,
    Click,
    Shortcut,
    Plugin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Open,
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HoverRules {
    pub trigger: Trigger,
    pub open_delay_ms: f64,
    pub close_delay_ms: f64,
    pub on_button: bool,
    pub closes_on_leave: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Session {
    opened: Option<OpenedBy>,
    hovering: bool,
    due: Option<(f64, Change)>,
}

impl Session {
    pub fn opened_by(&self) -> Option<OpenedBy> {
        self.opened
    }

    pub fn is_open(&self) -> bool {
        self.opened.is_some()
    }

    pub fn is_hovering(&self) -> bool {
        self.hovering
    }

    pub fn due_at(&self) -> Option<f64> {
        self.due.map(|(at, _)| at)
    }

    pub fn open(&mut self, by: OpenedBy) -> bool {
        self.due = None;
        let opens = self.opened.is_none();
        if opens || by != OpenedBy::Hover {
            self.opened = Some(by);
        }
        opens
    }

    pub fn close(&mut self) -> bool {
        self.due = None;
        self.opened.take().is_some()
    }

    pub fn toggle(&mut self, by: OpenedBy) -> Change {
        if self.close() {
            Change::Close
        } else {
            self.open(by);
            Change::Open
        }
    }

    pub fn hover(&mut self, inside: bool, rules: HoverRules, now: f64) {
        self.hovering = inside;
        let wants = match (self.is_open(), inside) {
            (false, true) if rules.trigger == Trigger::Hover && !rules.on_button => {
                Some((Change::Open, rules.open_delay_ms))
            }
            (true, false) if rules.closes_on_leave => Some((Change::Close, rules.close_delay_ms)),
            _ => None,
        };
        self.due = wants.map(|(change, delay)| match self.due {
            Some((at, before)) if before == change => (at, change),
            _ => (now + delay.max(0.0), change),
        });
    }

    pub fn opens_at(&self) -> Option<f64> {
        let (at, change) = self.due?;
        (change == Change::Open).then_some(at)
    }

    pub fn put_off(&mut self, until: f64) {
        if let Some((at, Change::Open)) = &mut self.due {
            *at = until;
        }
    }

    pub fn stand_down(&mut self) {
        self.due.take_if(|(_, change)| *change == Change::Open);
    }

    pub fn cancel_close(&mut self) {
        self.due.take_if(|(_, change)| *change == Change::Close);
    }

    pub fn due_change(&self, now: f64) -> Option<Change> {
        let (at, change) = self.due?;
        (now >= at).then_some(change)
    }

    pub fn tick(&mut self, now: f64) -> Option<Change> {
        let change = self.due_change(now)?;
        match change {
            Change::Open => self.open(OpenedBy::Hover),
            Change::Close => self.close(),
        };
        Some(change)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Visit {
    #[default]
    Off,
    Waiting(f64),
    Open,
    Ended,
}

impl Visit {
    pub fn begin(&mut self, open: bool, at: f64) {
        *self = if open { Self::Open } else { Self::Waiting(at + 60_000.0) };
    }

    pub fn opened(&mut self) {
        if *self != Self::Off {
            *self = Self::Open;
        }
    }

    pub fn folded(&mut self, at: f64) {
        if *self == Self::Open {
            *self = Self::Waiting(at + 10_000.0);
        }
    }

    pub fn due_at(self) -> Option<f64> {
        if let Self::Waiting(at) = self { Some(at) } else { None }
    }

    pub fn tick(&mut self, at: f64) -> bool {
        if self.due_at().is_some_and(|due| due <= at) {
            *self = Self::Ended;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod visits {
    use super::Visit;

    #[test]
    fn a_temporary_island_waits_for_a_minute_or_ten_seconds_after_its_last_fold() {
        let mut visit = Visit::Off;
        visit.begin(false, 0.0);
        assert!(!visit.tick(59_999.0));
        assert!(visit.tick(60_000.0));
        assert!(!visit.tick(61_000.0));
        visit.begin(true, 70_000.0);
        assert!(!visit.tick(180_000.0));
        visit.folded(180_000.0);
        assert!(!visit.tick(189_999.0));
        visit.opened();
        assert!(!visit.tick(190_000.0));
        visit.folded(200_000.0);
        assert!(visit.tick(210_000.0));
    }
}

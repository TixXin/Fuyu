pub const DWELL_MS: f64 = 160.0;
pub const RETRY_MS: f64 = 120.0;
pub const RETRIES: usize = 10;
pub const CLICK_WINDOW_MS: f64 = 1000.0;
pub const CARD_HOVER_MAX_MS: f64 = 30_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusMove {
    Take,
    Release,
    Keep,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pointer {
    pub expanded: bool,
    pub hovering: bool,
    pub editing: bool,
    pub selecting: bool,
    pub blocked: bool,
}

impl Pointer {
    pub fn focus(self) -> FocusMove {
        if self.hovering && !self.blocked {
            FocusMove::Take
        } else if self.expanded && (self.hovering || self.editing || self.selecting) {
            FocusMove::Keep
        } else {
            FocusMove::Release
        }
    }
}

pub fn opened_by_click(pressed_at: Option<f64>, now: f64) -> bool {
    pressed_at.is_some_and(|pressed| (0.0..=CLICK_WINDOW_MS).contains(&(now - pressed)))
}

pub fn card_stays(hovering: bool, since: f64, now: f64) -> bool {
    hovering && now - since < CARD_HOVER_MAX_MS
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Grip {
    #[default]
    Free,
    Asked(u32),
    Held,
    Away,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keyboard {
    grip: Grip,
    asked: u32,
}

impl Keyboard {
    pub fn holds(&self) -> bool {
        matches!(self.grip, Grip::Held | Grip::Away)
    }

    pub fn is_away(&self) -> bool {
        self.grip == Grip::Away
    }

    pub fn moved(&mut self, here: bool) {
        if self.holds() {
            self.grip = if here { Grip::Held } else { Grip::Away };
        }
    }

    pub fn ask(&mut self) -> Option<u32> {
        if self.grip == Grip::Held {
            return None;
        }
        self.asked = self.asked.wrapping_add(1);
        self.grip = Grip::Asked(self.asked);
        Some(self.asked)
    }

    pub fn answer(&mut self, ask: u32, taken: bool) -> bool {
        if self.grip != Grip::Asked(ask) {
            return false;
        }
        self.grip = if taken { Grip::Held } else { Grip::Free };
        true
    }

    pub fn release(&mut self) -> bool {
        std::mem::take(&mut self.grip) != Grip::Free
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Retry {
    next: Option<(f64, usize)>,
}

impl Retry {
    pub fn start(&mut self, now: f64) {
        self.next = Some((now + RETRY_MS, RETRIES));
    }

    pub fn stop(&mut self) {
        self.next = None;
    }

    pub fn due_at(&self) -> Option<f64> {
        self.next.map(|(at, _)| at)
    }

    pub fn tick(&mut self, now: f64, take: impl FnOnce() -> bool) {
        let Some((_, left)) = self.next.filter(|(at, _)| now >= *at) else {
            return;
        };
        let again = !take() && left > 1;
        self.next = again.then(|| (now + RETRY_MS, left - 1));
    }
}

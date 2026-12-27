use super::linger::Bounds;

pub const PAD_X: f64 = 10.0;
pub const PAD_Y: f64 = 6.0;
pub const FRESH_MS: f64 = 260.0;
pub const LEAST_STEP: f64 = 2.0;
pub const PROBE_MS: f64 = 220.0;
const NEARER_BY: f64 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub x: f64,
    pub y: f64,
    pub at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    OnButton,
    Heading,
    Probing,
    Body,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HoverWait {
    Delay(f64),
    Direction(f64),
    Button,
}

impl HoverWait {
    pub fn due_at(self) -> Option<f64> {
        match self {
            Self::Delay(at) | Self::Direction(at) => Some(at),
            Self::Button => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heading {
    previous: Option<Sample>,
    current: Option<Sample>,
}

fn step(from: Sample, to: Sample) -> (f64, f64) {
    (to.x - from.x, to.y - from.y)
}

fn is_real((dx, dy): (f64, f64)) -> bool {
    dx * dx + dy * dy >= LEAST_STEP * LEAST_STEP
}

fn distance(from: Sample, to: &Bounds) -> f64 {
    let dx = (to.left - from.x).max(from.x - to.right).max(0.0);
    let dy = (to.top - from.y).max(from.y - to.bottom).max(0.0);
    dx * dx + dy * dy
}

impl Heading {
    pub fn previous(&self) -> Option<Sample> {
        self.previous
    }

    pub fn current(&self) -> Option<Sample> {
        self.current
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn moved(&mut self, next: Sample) {
        let Some(current) = self
            .current
            .filter(|current| next.at - current.at <= FRESH_MS)
        else {
            *self = Self {
                previous: None,
                current: Some(next),
            };
            return;
        };
        let made = step(current, next);
        if made == (0.0, 0.0) {
            return;
        }
        let keeps = self.previous.is_some_and(|previous| {
            let before = step(previous, current);
            next.at - previous.at <= FRESH_MS
                && before.0 * made.0 + before.1 * made.1 >= 0.0
                && !is_real(made)
        });
        if !keeps {
            self.previous = Some(current);
        }
        self.current = Some(next);
    }

    pub fn is_toward(&self, buttons: &[Bounds], now: f64) -> bool {
        let Some((previous, current)) = self.previous.zip(self.current) else {
            return false;
        };
        now - current.at <= FRESH_MS
            && is_real(step(previous, current))
            && buttons
                .iter()
                .filter(|button| !button.is_empty())
                .any(|button| distance(current, button) + NEARER_BY < distance(previous, button))
    }

    pub fn intent(&self, buttons: &[Bounds], entered: Option<f64>, now: f64) -> Intent {
        if buttons.is_empty() {
            Intent::Body
        } else if self.current.is_some_and(|at| is_on(buttons, at.x, at.y)) {
            Intent::OnButton
        } else if self.is_toward(buttons, now) {
            Intent::Heading
        } else if entered.is_some_and(|entered| now < entered + PROBE_MS) {
            Intent::Probing
        } else {
            Intent::Body
        }
    }

    pub fn wait(&self, buttons: &[Bounds], entered: Option<f64>, now: f64) -> Option<HoverWait> {
        match self.intent(buttons, entered, now) {
            Intent::OnButton => Some(HoverWait::Button),
            Intent::Heading => Some(HoverWait::Direction(self.current?.at + FRESH_MS + 1.0)),
            Intent::Probing => Some(HoverWait::Direction(entered? + PROBE_MS)),
            Intent::Body => None,
        }
    }
}

pub fn is_on(buttons: &[Bounds], x: f64, y: f64) -> bool {
    is_within(buttons, (x, y), (PAD_X, PAD_Y))
}

pub fn is_within(buttons: &[Bounds], at: (f64, f64), (pad_x, pad_y): (f64, f64)) -> bool {
    buttons
        .iter()
        .filter(|button| !button.is_empty())
        .any(|button| {
            Bounds {
                left: button.left - pad_x,
                top: button.top - pad_y,
                right: button.right + pad_x,
                bottom: button.bottom + pad_y,
            }
            .contains(at)
        })
}

pub fn open_delay(delay_ms: f64, has_buttons: bool, waited_ms: f64) -> f64 {
    if has_buttons {
        delay_ms.max((PROBE_MS - waited_ms.max(0.0)).max(0.0))
    } else {
        delay_ms
    }
}

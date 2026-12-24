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

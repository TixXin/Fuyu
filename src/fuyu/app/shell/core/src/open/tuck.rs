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

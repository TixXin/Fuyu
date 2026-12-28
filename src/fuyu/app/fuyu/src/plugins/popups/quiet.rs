use std::{
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

use fuyu_api::{Failure, Point};
use fuyu_contracts_island::{OpenInstance, WindowKind};
use gpui::App;

use super::{At, Bridge, Inside};

const PER_SPAN: usize = 12;
const SPAN: Duration = Duration::from_secs(60);

pub(super) type Gate = Rc<dyn Fn(&str, &mut App) -> bool>;

fn later(why: &str) -> Failure {
    Failure::new("busy", why)
}

fn never(why: &str) -> Failure {
    Failure::new(Failure::UNSUPPORTED, why)
}

fn admitted(times: &mut VecDeque<Instant>, now: Instant) -> bool {
    while times.front().is_some_and(|then| now.duration_since(*then) >= SPAN) {
        times.pop_front();
    }
    let room = times.len() < PER_SPAN;
    if room {
        times.push_back(now);
    }
    room
}

impl Bridge {
    pub fn keeps_quiet_from(&self, may_come_up: impl Fn(&str, &mut App) -> bool + 'static) {
        *self.places.gate.borrow_mut() = Some(Rc::new(may_come_up));
    }

    pub(super) fn show_quietly(&self, plugin: &str, request: OpenInstance, cx: &mut App) -> Result<Rc<Inside>, Failure> {
        request.validate()?;
        let at = At::new(plugin, Point::Window, &request.id());
        let mut checked = self.check_window(at, None, cx)?;
        if let Some(held) = &checked.existing {
            if held.host.hidden.get() {
                return Err(never("showing a hidden window requires a user action"));
            }
            if held.popup().is_none_or(|popup| popup.read(cx).is_open()) {
                return Ok(held.host.clone());
            }
        }
        let small = matches!(WindowKind::of(&checked.point), Some(WindowKind::Popup | WindowKind::Small));
        if !small || checked.edge.is_some() {
            return Err(never("only pop-ups and small windows open without a user action"));
        }
        if self.has_another_quiet(&checked.at, cx) {
            return Err(later("one window per plugin may be open without a user action"));
        }
        let gate = self.places.gate.borrow().clone();
        if !gate.is_some_and(|may_come_up| may_come_up(plugin, cx)) {
            return Err(later("windows are held back by do not disturb, full screen or the plugin's switch"));
        }
        let now = cx.background_executor().now();
        if !admitted(self.places.opened_quietly.borrow_mut().entry(plugin.to_owned()).or_default(), now) {
            return Err(later("too many windows opened without a user action"));
        }
        checked.quiet = true;
        self.show_checked(checked, request.at, false, None, None, cx)
    }

    fn has_another_quiet(&self, wanted: &At, cx: &App) -> bool {
        self.popups.borrow().iter().any(|(at, held)| {
            at.plugin == wanted.plugin
                && at != wanted
                && held.host.quiet.get()
                && (held.host.hidden.get() || held.popup().is_some_and(|popup| popup.read(cx).is_open()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_without_a_user_action_is_capped_per_span() {
        let start = Instant::now();
        let mut times = VecDeque::new();
        for _ in 0..PER_SPAN {
            assert!(admitted(&mut times, start));
        }
        assert!(!admitted(&mut times, start + SPAN - Duration::from_millis(1)));
        assert_eq!(times.len(), PER_SPAN);
        assert!(admitted(&mut times, start + SPAN));
        assert_eq!(times.len(), 1);
    }
}

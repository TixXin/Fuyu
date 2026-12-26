use std::collections::BTreeMap;

use app_shell_core::desktop::plan::Spot;
use app_shell_native::{Panel, Point, Seen, shift_down};
use gpui::Context;

use super::{Desktop, Seat};

fn shift_target(seats: &BTreeMap<String, Seat>, previous: Option<&str>, cursor: Point) -> Option<String> {
    seats
        .iter()
        .filter(|(id, seat)| seat.through || previous == Some(id.as_str()))
        .find(|(_, seat)| seat.at.is_some_and(|at| at.contains(cursor)))
        .map(|(id, _)| id.clone())
}

impl Seat {
    fn can_pass_through(&self) -> bool {
        self.panel.as_ref().is_some_and(Panel::alive)
    }
}

impl Desktop {
    pub(super) fn can_pass_through(&self, id: &str) -> bool {
        self.seats.get(id).is_some_and(Seat::can_pass_through)
    }

    pub(super) fn click_through(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        if self.cards.set_click_through(id, on) {
            self.changed(cx);
        }
    }

    pub(super) fn check_shift(&mut self) {
        let visible = |seat: &Seat| seat.through && seat.at.is_some();
        if self.temporary.is_none() && !self.seats.values().any(visible) {
            return;
        }
        if !shift_down() {
            self.temporary = None;
            return;
        }
        let held = self.hold.as_ref().map(|hold| &hold.now.id);
        if held.is_some() && held == self.temporary.as_ref() {
            return;
        }
        self.temporary = (self.eyes.cursor)()
            .and_then(|cursor| shift_target(&self.seats, self.temporary.as_deref(), cursor));
    }

    pub(super) fn prepare_input(&mut self, spot: &Spot, cx: &mut Context<Self>) -> bool {
        let id = &spot.id;
        let (Some(seat), Some(card)) = (self.seats.get(id), self.cards.get(id)) else {
            return false;
        };
        let held = self.hold.as_ref().filter(|hold| hold.now.id == *id);
        let ground = held.map_or(spot.ground, |hold| hold.now.ground);
        let hidden = self.desks[ground].seen == Seen::Fullscreen;
        let requested = card.click_through && seat.can_pass_through();
        let lost = seat.drawn.as_ref().is_some_and(|shown| shown.is_drawn())
            && self.kind(&card.plugin, &card.widget).is_none();
        let ended = (hidden || !requested || lost) && self.temporary.as_ref() == Some(id);
        if ended {
            self.temporary = None;
        }
        let through = requested && self.temporary.as_ref() != Some(id);
        if seat.through != through || (hidden && seat.at.is_some()) || lost || ended {
            self.release_input(id, cx);
        }
        through
    }
}

#[cfg(test)]
mod tests {
    use app_shell_native::Pixels;

    use super::*;

    #[test]
    fn shift_only_opens_the_visible_copy_under_the_pointer() {
        let seat = |left| Seat {
            at: Some(Pixels::new(left, 16, 208, 144)),
            through: true,
            ..Seat::default()
        };
        let mut seats = BTreeMap::from([("1".to_owned(), seat(16)), ("2".to_owned(), seat(320))]);
        let first = Point { x: 40, y: 60 };
        let second = Point { x: 400, y: 60 };
        assert_eq!(shift_target(&seats, None, first).as_deref(), Some("1"));
        seats.get_mut("1").unwrap().through = false;
        assert_eq!(shift_target(&seats, None, first), None);
        assert_eq!(shift_target(&seats, Some("1"), first).as_deref(), Some("1"));
        assert_eq!(shift_target(&seats, Some("1"), second).as_deref(), Some("2"));
        seats.get_mut("2").unwrap().at = None;
        assert_eq!(shift_target(&seats, Some("1"), second), None);
    }
}

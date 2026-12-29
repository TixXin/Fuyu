use app_shell_core::bar::peek;
use gpui::{Pixels, Point, SharedString};

use super::{Face, Island};

impl Island {
    pub(super) fn set_peek_card_hovered(&mut self, in_drawer: bool, at: f64) -> bool {
        if in_drawer && !self.peek.card_hovered {
            self.peek.card_hovered = true;
            self.peek.paused_elapsed = Some((at - self.peek.rotate_from).max(0.0));
            true
        } else if !in_drawer && self.peek.card_hovered {
            self.peek.card_hovered = false;
            if let Some(elapsed) = self.peek.paused_elapsed.take() {
                self.peek.rotate_from = at - elapsed;
            }
            true
        } else {
            false
        }
    }

    fn still_in_peek_drawer(&self) -> bool {
        self.session.is_hovering()
            && self.shows_peek()
            && self.spot.is_some_and(|spot| self.in_peek_drawer_spot(spot))
    }

    fn stale_hovered_item(&self, in_drawer: bool) -> Option<Option<SharedString>> {
        if !self.session.is_hovering() || in_drawer || self.peek.hovered_item.is_none() {
            return None;
        }
        let item = self.spot.and_then(|spot| self.bar_item_at(spot));
        (item != self.peek.hovered_item).then_some(item)
    }

    fn sync_still_peek_pointer(&mut self, at: f64) -> bool {
        let in_drawer = self.still_in_peek_drawer();
        let mut changed = self.set_peek_card_hovered(in_drawer, at);
        if let Some(item) = self.stale_hovered_item(in_drawer) {
            self.peek.hovered_item = item;
            changed = true;
        }
        changed
    }

    pub(super) fn bar_item_at(&self, spot: (f64, f64)) -> Option<SharedString> {
        let spot = self.in_window(spot);
        let spots = self.peek.item_spots.borrow();
        spots
            .iter()
            .find(|(key, bounds)| {
                bounds.contains(spot) && self.trail.iter().any(|entry| entry.key == *key)
            })
            .map(|(key, _)| key.clone())
    }

    fn points_at_mapped_peek_item(&self, spot: (f64, f64)) -> bool {
        let Some(item) = self.bar_item_at(spot) else {
            return false;
        };
        let candidates = self.peek_candidates(0.0);
        peek::for_item(&candidates, &item, &self.settings.peek).is_some()
    }

    pub(super) fn should_expand_peek(&self) -> bool {
        if self.settings.peek_auto_expand_ms <= 0.0
            || !self.peek.open
            || self.wanted_face() != Face::Peek
            || !self.has_peek_content(0.0)
            || !self.session.is_hovering()
            || self.hover_blocked()
        {
            return false;
        }
        let Some(spot) = self.spot else {
            return false;
        };
        self.bounds().is_some_and(|bounds| bounds.contains(spot))
            && !self.in_peek_drawer_spot(spot)
            && !self.rests_on_button()
            && !self.points_at_mapped_peek_item(spot)
    }

    pub(in crate::island) fn peek_expand_changed(&self) -> bool {
        let in_drawer = self.still_in_peek_drawer();
        let expand = self.should_expand_peek();
        in_drawer != self.peek.card_hovered
            || self.stale_hovered_item(in_drawer).is_some()
            || expand != self.peek.expand_at.is_some()
            || (expand && self.peek.expand_delay_ms != self.settings.peek_auto_expand_ms)
    }

    pub(in crate::island) fn sync_peek_expand(&mut self, at: f64) -> bool {
        let mut changed = self.sync_still_peek_pointer(at);
        let expand = self.should_expand_peek();
        if expand != self.peek.expand_at.is_some()
            || (expand && self.peek.expand_delay_ms != self.settings.peek_auto_expand_ms)
        {
            self.peek.expand_delay_ms = if expand {
                self.settings.peek_auto_expand_ms
            } else {
                0.0
            };
            self.peek.expand_at = expand.then_some(at + self.settings.peek_auto_expand_ms);
            changed = true;
        }
        changed
    }

    pub(crate) fn in_peek_drawer(&self, at: Point<Pixels>) -> bool {
        self.in_peek_drawer_spot((f64::from(f32::from(at.x)), f64::from(f32::from(at.y))))
    }

    pub(in crate::island) fn in_peek_drawer_spot(&self, (x, y): (f64, f64)) -> bool {
        if !self.shows_peek() || self.drawn.is_none() {
            return false;
        }
        let (peek_width, peek_height) = self.peek_size();
        let (left, top) = self.put.spot_of((peek_width, peek_height));
        let drawer_height = self.settings.peek.drawer().min(peek_height);
        let right = left + peek_width;
        let drawer_top = top + (peek_height - drawer_height).max(0.0);
        let bottom = top + peek_height;
        (left..=right).contains(&x) && (drawer_top..=bottom).contains(&y)
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use app_kit::{Tone, button::ButtonStyle, icon::IconSource};
    use app_shell_core::{arbiter::lane::Lane, bar::{peek::{PeekLayout, WhenEmpty}, room::WidthMode}, open::collapse::Trigger, place::{Edge, Position, STAGE_HEIGHT, STAGE_WIDTH}, settings::IslandSettings};
    use app_shell_native::{Pixels as Area, Screen};
    use gpui::{Pixels, Point, TestAppContext, point, px};

    use crate::{Deed, Face, Ground, HoverButton, HoverEntry, Room, tests::{AWAY, BAR, Bench, bench_with, trail}};

    fn auto_settings(ms: f64) -> IslandSettings {
        IslandSettings { trigger: Trigger::Preview, peek_auto_expand_ms: ms, bar_mode: WidthMode::Fixed, bar_fixed_width: 360.0, ..IslandSettings::default() }
    }

    fn hover_card(plugin: &'static str, title: &'static str, buttons: Vec<HoverButton>) -> HoverEntry {
        HoverEntry { key: format!("{plugin}#card").into(), plugin: plugin.into(), title: title.into(), body: format!("detail {plugin}").into(), icon: Some(IconSource::Name("music".into())), tone: Tone::Accent, lane: Lane::Ongoing, page: Some(plugin.into()), buttons, ..HoverEntry::default() }
    }

    fn action(id: &'static str, label: &'static str) -> HoverButton {
        HoverButton { action: id.to_owned(), label: label.into(), name: label.into(), style: ButtonStyle::Primary, ..HoverButton::default() }
    }

    fn center_of(bench: &mut Bench<'_>, label: &str) -> Point<Pixels> {
        let (l, t, r, b) = bench.sides(label).expect("node bounds");
        point(px(((l + r) / 2.0) as f32), px(((t + b) / 2.0) as f32))
    }

    fn wait_face(bench: &mut Bench<'_>, ms: u64, face: Face) {
        bench.wait(ms);
        assert_eq!(bench.face(), face);
    }

    fn hold(bench: &mut Bench<'_>, at: Point<Pixels>, ms: u64, face: Face) {
        bench.move_to(at);
        wait_face(bench, ms, face);
    }

    fn fold_away(bench: &mut Bench<'_>) {
        bench.ask(|i, w, cx| i.fold(w, cx));
        bench.move_to(AWAY);
        bench.wait(400);
    }

    #[gpui::test]
    fn card_buttons_keycaps_and_dots_hold_off_auto_expand_until_back_on_blank(cx: &mut TestAppContext) {
        let mut bench = bench_with(cx, auto_settings(1_000.0));
        let pause = HoverButton { shortcut: "Ctrl+Alt+P".into(), confirm: Some("再按一次".into()), ..action("pause", "暂停") };
        bench.ask(|i, _, cx| i.set_hovers(vec![hover_card("a", "Rust Song", vec![pause]), hover_card("b", "Node Queue", vec![action("next", "下一首")]), hover_card("c", "Third", vec![])], cx));
        hold(&mut bench, BAR, 750, Face::Peek);
        bench.deeds();
        let card_body = center_of(&mut bench, "a：Rust Song");
        hold(&mut bench, card_body, 500, Face::Peek);
        let pause_btn = center_of(&mut bench, "a：暂停");
        hold(&mut bench, pause_btn, 600, Face::Peek);
        bench.press("a：暂停");
        assert!(bench.shows("a：再按一次"));
        wait_face(&mut bench, 600, Face::Peek);
        bench.press("a：再按一次");
        assert_eq!(bench.deeds(), [Deed::HoverPressed { key: "a#card".into(), action: Some("pause".to_owned()) }]);
        let dot_two = center_of(&mut bench, "Node Queue");
        bench.move_to(dot_two);
        bench.click(dot_two);
        wait_face(&mut bench, 1_200, Face::Peek);
        assert!(bench.shows("b：Node Queue"));
        bench.move_to(BAR);
        bench.wait(300);
        hold(&mut bench, point(px(540.0), px(12.0)), 400, Face::Peek);
        wait_face(&mut bench, 350, Face::Panel);
    }

    #[gpui::test]
    fn mapped_items_pause_while_plain_items_withdraw_stop_hide_and_layout_changes_recalculate(cx: &mut TestAppContext) {
        let mut bench = bench_with(cx, auto_settings(1_000.0));
        bench.ask(|i, _, cx| {
            i.set_trail(vec![trail("a", Some("a")), trail("c", Some("c"))], cx);
            i.set_hovers(vec![hover_card("a", "Alpha", vec![]), hover_card("b", "Beta", vec![])], cx);
        });
        bench.redraw();
        hold(&mut bench, BAR, 700, Face::Peek);
        let mapped = center_of(&mut bench, "trail a：some words");
        hold(&mut bench, mapped, 1_200, Face::Peek);
        bench.ask(|i, _, cx| i.set_hovers(vec![hover_card("b", "Beta", vec![])], cx));
        wait_face(&mut bench, 700, Face::Peek);
        wait_face(&mut bench, 360, Face::Panel);
        fold_away(&mut bench);
        let plain = center_of(&mut bench, "trail c：some words");
        hold(&mut bench, plain, 700, Face::Peek);
        wait_face(&mut bench, 360, Face::Panel);
        fold_away(&mut bench);
        let mut dual = auto_settings(1_000.0);
        dual.peek.layout = PeekLayout::Dual;
        bench.ask(|i, _, cx| {
            i.set_settings(dual.clone(), cx);
            i.set_hovers(vec![hover_card("a", "Alpha", vec![action("act_a", "操作甲")]), hover_card("b", "Beta", vec![action("act_b", "操作乙")])], cx);
        });
        hold(&mut bench, BAR, 600, Face::Peek);
        let right_btn = center_of(&mut bench, "操作乙");
        hold(&mut bench, right_btn, 700, Face::Peek);
        let mut hidden_a = dual;
        hidden_a.peek.order = vec!["b".into(), "a".into()];
        hidden_a.peek.hidden = vec!["a".into()];
        hidden_a.peek.layout = PeekLayout::Single;
        bench.ask(|i, _, cx| { i.set_settings(hidden_a, cx); i.set_room(Room { width: 820.0, height: 600.0 }, cx); });
        hold(&mut bench, mapped, 1_060, Face::Panel);
        bench.ask(|i, w, cx| { i.fold(w, cx); i.set_settings(auto_settings(1_000.0), cx); });
        bench.move_to(AWAY);
        bench.wait(400);
        hold(&mut bench, mapped, 600, Face::Peek);
        bench.ask(|i, w, cx| i.plugin_stopped("a", w, cx));
        wait_face(&mut bench, 1_060, Face::Panel);
    }

    #[gpui::test]
    fn bottom_dock_default_zero_still_shrink_leave_and_wheel_keep_their_behavior(cx: &mut TestAppContext) {
        let mut off = auto_settings(0.0);
        off.peek.empty = WhenEmpty::Summary;
        off.peek.layout = PeekLayout::Dual;
        let mut bench = bench_with(cx, off);
        bench.ask(|i, _, cx| i.set_hovers(vec![hover_card("a", "One", vec![]), hover_card("b", "Two", vec![]), hover_card("c", "Three", vec![])], cx));
        hold(&mut bench, BAR, 1_800, Face::Peek);
        hold(&mut bench, point(px(720.0), px(65.0)), 4_500, Face::Peek);
        assert!(bench.shows("a：One"));
        bench.ask(|i, _, cx| i.set_room(Room { width: 420.0, height: 600.0 }, cx));
        bench.redraw();
        bench.wait(2_500);
        assert!(bench.shows("c：Three"));
        hold(&mut bench, AWAY, 260, Face::Bar);
        let area = Area::new(0, 0, 1000, 700);
        let ground = Ground { screens: Rc::new(move || vec![Screen { id: "bottom".into(), area, work: area, primary: true, scale: 1.0, notch: None }]), cursor: Rc::new(|| None) };
        let bottom = Position { edge: Some(Edge::Bottom), along: Some(0.5), ..Position::at((1000 - STAGE_WIDTH as i32) / 2, 700 - STAGE_HEIGHT as i32) };
        bench.ask(|i, _, cx| {
            i.set_settings(auto_settings(1_000.0), cx);
            i.set_ground(ground, cx);
            i.set_position(Some(bottom), cx);
            i.set_hovers(vec![hover_card("a", "Bottom Song", vec![action("pause", "暂停")])], cx);
        });
        bench.redraw();
        let (bottom_enter, upper_blank) = (point(px(500.0), px(682.0)), point(px(500.0), px(628.0)));
        hold(&mut bench, bottom_enter, 1_250, Face::Peek);
        bench.press("暂停");
        assert_eq!(bench.face(), Face::Peek);
        hold(&mut bench, upper_blank, 700, Face::Peek);
        hold(&mut bench, bottom_enter, 600, Face::Peek);
        bench.wheel(bottom_enter, -40.0);
        assert_eq!(bench.face(), Face::Panel);
    }
}

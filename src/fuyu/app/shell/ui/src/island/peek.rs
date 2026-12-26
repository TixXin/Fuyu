use std::collections::HashMap;

use app_kit::{Theme, Tone, icon::IconSource};
use app_shell_core::{
    arbiter::{lane::Lane, limits::Part},
    bar::peek::{self, Peek, PeekLayout, WhenEmpty, day_clock},
    open::{collapse::Trigger, heading::HoverWait, session::OpenedBy},
};
use gpui::{
    AnyElement, App, Context, ModifiersChangedEvent, Pixels, Point, ScrollEvent, SharedString,
    Window,
};

use super::{Face, Island, now};
use crate::{
    bar::ItemSpots,
    host::{Deed, HoverEntry},
    peek::{Dot, PeekDrawer},
    words::{Word, date_text},
};

const WHEEL_STEP: f64 = 4.0;

pub(super) struct PeekState {
    entries: Vec<HoverEntry>,
    since: HashMap<SharedString, (bool, f64)>,
    seen: Vec<SharedString>,
    pub(super) item_spots: ItemSpots,
    hovered_item: Option<SharedString>,
    open: bool,
    armed: bool,
    alt_down: bool,
    card_hovered: bool,
    pub(super) opening: Option<HoverWait>,
    close_at: Option<f64>,
    expand_at: Option<f64>,
    rotate_from: f64,
    paused_elapsed: Option<f64>,
    manual_turn: Option<usize>,
}

impl Default for PeekState {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            since: HashMap::new(),
            seen: Vec::new(),
            item_spots: ItemSpots::default(),
            hovered_item: None,
            open: false,
            armed: true,
            alt_down: false,
            card_hovered: false,
            opening: None,
            close_at: None,
            expand_at: None,
            rotate_from: 0.0,
            paused_elapsed: None,
            manual_turn: None,
        }
    }
}

struct Chosen<'a> {
    ordered: Vec<Peek>,
    dots: Vec<Dot>,
    entries: Vec<&'a HoverEntry>,
}

impl Island {
    pub fn set_hovers(&mut self, hovers: Vec<HoverEntry>, cx: &mut Context<Self>) {
        let at = now(cx);
        let mut next_since = HashMap::with_capacity(hovers.len());
        for entry in &hovers {
            let asks_urgent = self.desk.lane(&entry.plugin, entry.lane) == Lane::NeedsYou;
            let started = match self.peek.since.get(&entry.key) {
                Some(&(true, before)) if asks_urgent => before,
                _ => at,
            };
            next_since.insert(entry.key.clone(), (asks_urgent, started));
        }
        self.peek.since = next_since;
        self.peek.entries = hovers;
        let before = self.peek.opening.and_then(HoverWait::due_at);
        self.peek_sync(at);
        if self.peek.opening.and_then(HoverWait::due_at) != before {
            self.refresh_waits(cx);
        }
        self.report_hovers(cx);
        cx.notify();
    }

    pub fn peek(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = now(cx);
        if self.can_peek(at) {
            self.open_peek_now(at);
            self.changed(window, cx);
        }
    }

    pub(super) fn drop_hovers(&mut self, plugin: &str, cx: &mut Context<Self>) {
        self.peek.entries.retain(|entry| entry.plugin != plugin);
        let kept: Vec<_> = self
            .peek
            .entries
            .iter()
            .map(|entry| entry.key.clone())
            .collect();
        self.peek.since.retain(|key, _| kept.contains(key));
        self.peek_sync(now(cx));
        self.report_hovers(cx);
    }

    pub(super) fn shows_peek(&self) -> bool {
        self.peek.open && self.can_peek_now()
    }

    fn can_peek_now(&self) -> bool {
        self.settings.trigger == Trigger::Preview
            && !self.is_open()
            && !self.away.hidden
            && !self.away.is_away()
            && !self.away.yielding.tuck
            && !self.away.yielding.quiet
            && !self.away.yielding.lets_through
            && !self.away.paused
            && !self.desk.is_quiet()
            && self.desk.banners().shown().is_none()
            && !self.lists_more()
            && !self.over_bar_grip()
            && !self.put.is_dragging()
            && !self.put.was_dragged()
            && !self.files.is_over()
            && (self.peek.open || !self.line_acts_without_page())
    }

    pub(super) fn can_peek(&self, at: f64) -> bool {
        self.can_peek_now() && self.has_peek_content(at)
    }

    fn has_peek_content(&self, at: f64) -> bool {
        let candidates = self.peek_candidates(at);
        !peek::ordered(&candidates, &self.settings.peek).is_empty()
            || self.settings.peek.empty != WhenEmpty::Hide
    }

    fn is_entry_urgent(&self, entry: &HoverEntry, at: f64) -> (bool, Option<f64>) {
        if self.desk.lane(&entry.plugin, entry.lane) != Lane::NeedsYou {
            return (false, None);
        }
        let Some(&(true, started)) = self.peek.since.get(&entry.key) else {
            return (false, None);
        };
        let lasts = Part::UrgentCard
            .lasts_ms(Lane::NeedsYou, entry.urgent_ms)
            .unwrap_or(0.0);
        let until = started + lasts;
        if at < until {
            (true, Some(until))
        } else {
            (false, None)
        }
    }

    fn sorted_hover_entries(&self) -> Vec<&HoverEntry> {
        let order = self.desk.order();
        let mut entries: Vec<&HoverEntry> = self.peek.entries.iter().collect();
        entries.sort_by_key(|entry| {
            let lane = self.desk.lane(&entry.plugin, entry.lane);
            let place = order
                .iter()
                .position(|plugin| plugin == entry.plugin.as_ref())
                .unwrap_or(order.len());
            (std::cmp::Reverse(lane), place)
        });
        entries
    }

    fn peek_candidates(&self, at: f64) -> Vec<Peek> {
        self.sorted_hover_entries()
            .into_iter()
            .map(|entry| {
                let items = self
                    .trail
                    .iter()
                    .filter(|trail| trail.plugin == entry.plugin)
                    .map(|trail| trail.key.to_string())
                    .collect();
                Peek {
                    plugin: entry.plugin.to_string(),
                    urgent: self.is_entry_urgent(entry, at).0,
                    items,
                }
            })
            .collect()
    }

    fn since_peek_ms(&self, at: f64) -> f64 {
        self.peek
            .paused_elapsed
            .unwrap_or_else(|| (at - self.peek.rotate_from).max(0.0))
    }

    fn choose_peeks(&self, at: f64, lang: app_kit::Lang) -> Chosen<'_> {
        let candidates = self.peek_candidates(at);
        let ordered: Vec<Peek> = peek::ordered(&candidates, &self.settings.peek)
            .into_iter()
            .cloned()
            .collect();
        let together = match self.settings.peek.layout {
            PeekLayout::Single => 1,
            PeekLayout::Dual => 2,
        };
        let turns = ordered.len().div_ceil(together).max(1);
        let matched = self
            .peek
            .hovered_item
            .as_deref()
            .and_then(|item| peek::for_item(&candidates, item, &self.settings.peek))
            .cloned();

        let (shown, active_turn) = if let Some(first) = matched {
            let index = ordered
                .iter()
                .position(|card| card.plugin == first.plugin)
                .unwrap_or(0);
            let mut picked = vec![first];
            if together > 1
                && let Some(second) = ordered
                    .iter()
                    .find(|card| card.plugin != picked[0].plugin)
                    .cloned()
            {
                picked.push(second);
            }
            (picked, index / together)
        } else if let Some(turn) = self.peek.manual_turn.filter(|_| !ordered.is_empty()) {
            let turn = turn % turns;
            let picked = ordered
                .iter()
                .skip(turn * together)
                .take(together)
                .cloned()
                .collect();
            (picked, turn)
        } else {
            let refs: Vec<&Peek> = ordered.iter().collect();
            let picked: Vec<Peek> = peek::shown(&refs, &self.settings.peek, self.since_peek_ms(at))
                .into_iter()
                .cloned()
                .collect();
            let turn = picked
                .first()
                .and_then(|first| ordered.iter().position(|card| card.plugin == first.plugin))
                .map_or(0, |index| index / together);
            (picked, turn)
        };

        let find_entry = |plugin: &str| {
            self.peek
                .entries
                .iter()
                .find(|entry| entry.plugin.as_ref() == plugin)
        };
        let entries: Vec<&HoverEntry> = shown
            .iter()
            .filter_map(|card| find_entry(&card.plugin))
            .collect();
        let dots = if turns > 1 {
            (0..turns)
                .map(|turn| {
                    let lead = &ordered[turn * together];
                    let title = find_entry(&lead.plugin)
                        .filter(|entry| !entry.title.is_empty())
                        .map(|entry| entry.title.clone())
                        .unwrap_or_else(|| {
                            if lead.plugin.is_empty() {
                                Word::HoverPreview.shared(lang)
                            } else {
                                lead.plugin.clone().into()
                            }
                        });
                    Dot {
                        turn,
                        title,
                        active: turn == active_turn,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        Chosen {
            ordered,
            dots,
            entries,
        }
    }

    fn empty_card(&self, at: f64, lang: app_kit::Lang) -> Option<HoverEntry> {
        let clock = day_clock(at, self.host.utc_offset_minutes() * 60);
        let date = date_text(clock.month, clock.day, clock.weekday, lang);
        match self.settings.peek.empty {
            WhenEmpty::Hide => None,
            WhenEmpty::Summary => Some(HoverEntry {
                title: date,
                body: Word::TodaySummary.shared(lang),
                icon: Some(IconSource::Name("sparkles".into())),
                tone: Tone::Accent,
                ..HoverEntry::default()
            }),
            WhenEmpty::Clock => Some(HoverEntry {
                title: format!("{:02}:{:02}", clock.hour, clock.minute).into(),
                body: date,
                icon: Some(IconSource::Name("clock".into())),
                tone: Tone::Plain,
                ..HoverEntry::default()
            }),
        }
    }

    pub(super) fn peek_live_pages(&self) -> Vec<Option<&str>> {
        let candidates = self.peek_candidates(0.0);
        peek::ordered(&candidates, &self.settings.peek)
            .into_iter()
            .filter_map(|card| {
                self.peek
                    .entries
                    .iter()
                    .find(|entry| entry.plugin.as_ref() == card.plugin)
            })
            .map(|entry| entry.page.as_deref())
            .collect()
    }

    pub(crate) fn peek_size(&self) -> (f64, f64) {
        let bar_width = if self.plan.width > 0.0 {
            self.plan.width
        } else {
            self.bare_width
        };
        let bar_height = self.bar_height();
        let panel = self.panel_size();
        let max_width = (self.room.width - 32.0).max(120.0).min(self.room.width);
        let max_height = (self.room.height - 32.0)
            .max(peek::DRAWER)
            .min(self.room.height);
        let width = peek::width(bar_width, panel.width, self.settings.peek.layout).min(max_width);
        let height = peek::height(bar_height).min(max_height);
        (width, height)
    }

    pub(super) fn draw_peek(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let at = now(cx);
        let (width, height) = self.peek_size();
        let drawer_height = peek::DRAWER.min(height);
        let top = (height - drawer_height).max(0.0);
        let chosen = self.choose_peeks(at, theme.lang);
        let cards: Vec<HoverEntry> = if chosen.entries.is_empty() {
            self.empty_card(at, theme.lang).into_iter().collect()
        } else {
            chosen.entries.into_iter().cloned().collect()
        };
        PeekDrawer {
            width: width as f32,
            height: height as f32,
            top: top as f32,
            cards,
            dots: chosen.dots,
        }
        .draw(theme, cx)
    }

    fn open_peek_now(&mut self, at: f64) {
        self.peek.opening = None;
        self.peek.close_at = None;
        self.peek.open = true;
        self.peek.rotate_from = at;
        self.peek.paused_elapsed = None;
        self.peek.manual_turn = None;
        self.peek.expand_at = (self.settings.peek_auto_expand_ms > 0.0
            && self.session.is_hovering())
        .then_some(at + self.settings.peek_auto_expand_ms);
    }

    pub(super) fn close_peek(&mut self, disarm: bool) {
        self.peek.open = false;
        self.peek.opening = None;
        self.peek.close_at = None;
        self.peek.expand_at = None;
        self.peek.card_hovered = false;
        self.peek.paused_elapsed = None;
        self.peek.manual_turn = None;
        self.peek.hovered_item = None;
        if disarm && self.session.is_hovering() {
            self.peek.armed = false;
        }
    }

    pub(super) fn dismiss_peek(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_peek(true);
        self.changed(window, cx);
    }

    fn sync_hover_trigger(&mut self) {
        if self.settings.trigger == Trigger::Preview
            && !self.peek.alt_down
            && let Some(wait) = self.session.opening()
        {
            self.peek.armed = true;
            self.peek.opening = Some(wait);
        } else if self.settings.trigger == Trigger::Hover
            && let Some(wait) = self.peek.opening.take()
        {
            self.session.wait_to_open(wait);
        }
        self.cancel_blocked_hover();
    }

    pub(super) fn peek_sync(&mut self, at: f64) {
        self.sync_hover_trigger();
        if !self.peek.open
            && self.settings.trigger == Trigger::Preview
            && self.session.is_hovering()
            && self.hover_blocked()
        {
            self.close_peek(true);
            return;
        }
        if !self.can_peek(at) {
            let blocked_while_hovering = !self.can_peek_now() && self.session.is_hovering();
            if !blocked_while_hovering && self.peek.opening == Some(HoverWait::Button) {
                return;
            }
            if self.peek.open || self.peek.opening.is_some() {
                self.close_peek(blocked_while_hovering);
            } else if blocked_while_hovering {
                self.peek.armed = false;
            }
            return;
        }
        if !self.peek.open
            && self.peek.opening.is_none()
            && self.session.is_hovering()
            && self.peek.armed
            && !self.peek.alt_down
        {
            self.peek.opening = Some(HoverWait::Delay(at + self.opens_after()));
        }
    }

    pub(super) fn peek_hover(&mut self, inside: bool, at: f64) {
        if !inside {
            self.peek.opening = None;
            self.peek.expand_at = None;
            self.peek.card_hovered = false;
            self.peek.paused_elapsed = None;
            self.peek.hovered_item = None;
            self.peek.armed = true;
            if self.peek.open && self.peek.close_at.is_none() {
                self.peek.close_at = Some(at + peek::LEAVE_MS);
            }
            return;
        }
        self.peek.close_at = None;
        if self.peek.open {
            if self.settings.peek_auto_expand_ms > 0.0 && self.peek.expand_at.is_none() {
                self.peek.expand_at = Some(at + self.settings.peek_auto_expand_ms);
            }
        } else {
            self.peek_sync(at);
        }
    }

    pub(super) fn peek_moved(&mut self, spot: Option<(f64, f64)>, inside: bool, at: f64) -> bool {
        let in_drawer =
            inside && self.shows_peek() && spot.is_some_and(|spot| self.in_peek_drawer_spot(spot));
        let mut changed = false;
        if in_drawer && !self.peek.card_hovered {
            self.peek.card_hovered = true;
            self.peek.paused_elapsed = Some((at - self.peek.rotate_from).max(0.0));
            changed = true;
        } else if !in_drawer && self.peek.card_hovered {
            self.peek.card_hovered = false;
            if let Some(elapsed) = self.peek.paused_elapsed.take() {
                self.peek.rotate_from = at - elapsed;
            }
            changed = true;
        }
        if !inside {
            if self.peek.hovered_item.take().is_some() {
                changed = true;
            }
        } else if !in_drawer {
            let item = spot.and_then(|spot| self.bar_item_at(spot));
            if item != self.peek.hovered_item {
                self.peek.hovered_item = item;
                if self.peek.hovered_item.is_some() {
                    self.peek.manual_turn = None;
                }
                changed = true;
            }
        }
        changed
    }

    fn bar_item_at(&self, spot: (f64, f64)) -> Option<SharedString> {
        let spots = self.peek.item_spots.borrow();
        spots
            .iter()
            .find(|(_, bounds)| bounds.contains(spot))
            .map(|(key, _)| key.clone())
    }

    pub(crate) fn in_peek_drawer(&self, at: Point<Pixels>) -> bool {
        self.in_peek_drawer_spot((f64::from(f32::from(at.x)), f64::from(f32::from(at.y))))
    }

    pub(super) fn in_peek_drawer_spot(&self, (x, y): (f64, f64)) -> bool {
        if !self.shows_peek() {
            return false;
        }
        let Some(drawn) = self.drawn else {
            return false;
        };
        let (peek_width, peek_height) = self.peek_size();
        let drawer_height = peek::DRAWER.min(peek_height);
        let center_x = f64::from(drawn.left) + f64::from(drawn.width) / 2.0;
        let width = peek_width.max(f64::from(drawn.width));
        let left = center_x - width / 2.0;
        let right = center_x + width / 2.0;
        let drawer_top = f64::from(drawn.top) + (peek_height - drawer_height).max(0.0);
        let bottom = f64::from(drawn.top) + peek_height.max(f64::from(drawn.height));
        (left..=right).contains(&x) && (drawer_top..=bottom).contains(&y)
    }

    pub(super) fn peek_mouse_down(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.shows_peek() && self.in_peek_drawer(at) {
            return;
        }
        let had = self.peek.open || self.peek.opening.is_some();
        self.peek.armed = false;
        self.close_peek(true);
        if had {
            self.changed(window, cx);
        }
    }

    pub(super) fn modifiers_changed(
        &mut self,
        event: &ModifiersChangedEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_alt_down(event.modifiers.alt, window, cx);
    }

    pub(super) fn set_alt_down(&mut self, alt: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.resize_alt(alt, cx);
        self.peek.alt_down = alt;
        if alt {
            let had = self.peek.open || self.peek.opening.is_some();
            if self.session.is_hovering() {
                self.peek.armed = false;
            }
            self.close_peek(true);
            if had {
                self.changed(window, cx);
            }
        }
    }

    pub(super) fn peek_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = now(cx);
        if let Some(due) = self.peek.opening.and_then(HoverWait::due_at)
            && at >= due
        {
            if self.hover_blocked() || !self.can_peek(at) {
                self.close_peek(false);
            } else if let Some(wait) = self.aim_wait(at) {
                self.peek.opening = Some(wait);
            } else {
                self.open_peek_now(at);
            }
        }
        if let Some(due) = self.peek.close_at
            && at >= due
        {
            self.close_peek(false);
        }
        if let Some(due) = self.peek.expand_at
            && at >= due
        {
            self.close_peek(true);
            if self.session.open(OpenedBy::Hover) {
                self.presses.hover_opened(at);
                self.opened(None, window, cx);
            }
        }
        self.peek_sync(at);
    }

    pub(super) fn peek_due_at(&self, at: f64) -> Option<f64> {
        let urgent_due = self
            .peek
            .entries
            .iter()
            .filter_map(|entry| self.is_entry_urgent(entry, at).1)
            .min_by(f64::total_cmp);
        let rotate_due = self.shows_peek().then(|| {
            let chosen = self.choose_peeks(at, app_kit::Lang::En);
            let together = match self.settings.peek.layout {
                PeekLayout::Single => 1,
                PeekLayout::Dual => 2,
            };
            let turns = chosen.ordered.len().div_ceil(together);
            let urgent = chosen.ordered.first().is_some_and(|card| card.urgent);
            if chosen.ordered.is_empty() {
                (self.settings.peek.empty != WhenEmpty::Hide)
                    .then(|| day_clock(at, self.host.utc_offset_minutes() * 60).next_minute_ms)
            } else if turns > 1
                && self.settings.peek.rotates
                && !urgent
                && !self.peek.card_hovered
                && self.peek.hovered_item.is_none()
                && self.peek.manual_turn.is_none()
            {
                let elapsed = (at - self.peek.rotate_from).max(0.0);
                let step = (elapsed / peek::ROTATE_MS).floor() + 1.0;
                Some(self.peek.rotate_from + step * peek::ROTATE_MS)
            } else {
                None
            }
        });
        [
            self.peek.opening.and_then(HoverWait::due_at),
            self.peek.close_at,
            self.peek.expand_at,
            urgent_due,
            rotate_due.flatten(),
        ]
        .into_iter()
        .flatten()
        .min_by(f64::total_cmp)
    }

    pub(super) fn report_hovers(&mut self, cx: &mut App) {
        let showing: Vec<SharedString> = if self.wanted_face() == Face::Peek {
            let chosen = self.choose_peeks(now(cx), app_kit::Lang::En);
            chosen
                .entries
                .into_iter()
                .map(|entry| entry.key.clone())
                .filter(|key| !key.is_empty())
                .collect()
        } else {
            Vec::new()
        };
        if showing != self.peek.seen {
            self.peek.seen = showing.clone();
            self.tell(Deed::HoverSeen { keys: showing }, cx);
        }
    }

    pub(crate) fn hover_card_pressed(
        &mut self,
        key: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if key.is_empty() {
            self.close_peek(true);
            self.unfold(OpenedBy::Click, window, cx);
            return;
        }
        let Some(entry) = self
            .peek
            .entries
            .iter()
            .find(|entry| entry.key == *key)
            .cloned()
        else {
            return;
        };
        self.close_peek(true);
        if entry.has_action {
            self.tell(
                Deed::HoverPressed {
                    key: entry.key,
                    action: None,
                },
                cx,
            );
            self.changed(window, cx);
        } else if let Some(page) = entry.page {
            self.open_at(Some(&page), OpenedBy::Click, window, cx);
        } else {
            self.open_page_of(&entry.plugin, window, cx);
        }
    }

    pub(crate) fn hover_button_pressed(
        &mut self,
        key: &SharedString,
        action: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tell(
            Deed::HoverPressed {
                key: key.clone(),
                action: Some(action.to_owned()),
            },
            cx,
        );
    }

    pub(crate) fn select_peek(&mut self, turn: usize, window: &mut Window, cx: &mut Context<Self>) {
        let at = now(cx);
        let chosen = self.choose_peeks(at, app_kit::Lang::En);
        let together = match self.settings.peek.layout {
            PeekLayout::Single => 1,
            PeekLayout::Dual => 2,
        };
        let turns = chosen.ordered.len().div_ceil(together).max(1);
        let turn = turn % turns;
        let urgent = chosen.ordered.first().is_some_and(|card| card.urgent);
        self.peek.hovered_item = None;
        let offset = turn as f64 * peek::ROTATE_MS;
        self.peek.rotate_from = at - offset;
        if self.peek.card_hovered {
            self.peek.paused_elapsed = Some(offset);
        }
        self.peek.manual_turn = (!self.settings.peek.rotates || urgent).then_some(turn);
        self.changed(window, cx);
    }

    pub(super) fn step_peek(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let at = now(cx);
        let chosen = self.choose_peeks(at, app_kit::Lang::En);
        let together = match self.settings.peek.layout {
            PeekLayout::Single => 1,
            PeekLayout::Dual => 2,
        };
        let turns = chosen.ordered.len().div_ceil(together);
        if turns <= 1 {
            return;
        }
        let current = chosen
            .dots
            .iter()
            .find(|dot| dot.active)
            .map_or(0, |dot| dot.turn);
        let next = if forward {
            (current + 1) % turns
        } else {
            (current + turns - 1) % turns
        };
        self.select_peek(next, window, cx);
    }

    pub(super) fn peek_scrolled(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.face != Face::Peek {
            return false;
        }
        let moved = event.delta.pixel_delta(window.line_height());
        let down = -f64::from(f32::from(moved.y));
        let mut sideways = -f64::from(f32::from(moved.x));
        if event.modifiers.shift && sideways.abs() <= f64::EPSILON {
            sideways = down;
        }
        if sideways.abs() > down.abs() && sideways.abs() >= WHEEL_STEP {
            self.step_peek(sideways > 0.0, window, cx);
            true
        } else if down >= WHEEL_STEP {
            self.close_peek(true);
            self.unfold(OpenedBy::Click, window, cx);
            true
        } else if down <= -WHEEL_STEP {
            self.dismiss_peek(window, cx);
            true
        } else {
            false
        }
    }
}

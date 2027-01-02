mod choose;
mod expand;
mod pages;
mod targets;
mod turns;

use std::collections::HashMap;

use app_shell_core::{
    arbiter::{lane::Lane, limits::Part},
    bar::peek::{self, Peek, WhenEmpty, day_clock},
    open::{collapse::Trigger, heading::HoverWait, session::OpenedBy},
    pages::wheel::Wheel,
};
use gpui::{
    AnyWindowHandle, Context, ModifiersChangedEvent, MouseButton, MouseDownEvent,
    SharedString, Window,
};

use super::{Face, Island, now};
use crate::{
    bar::ItemSpots,
    host::HoverEntry,
};

#[derive(Clone, Debug, PartialEq)]
struct UrgentWindow {
    started: f64,
    until: f64,
    title: SharedString,
    body: SharedString,
}

impl UrgentWindow {
    fn matches(&self, entry: &HoverEntry) -> bool {
        says_the_same(&self.title, &entry.title) && says_the_same(&self.body, &entry.body)
    }
}

fn says_the_same(one: &str, other: &str) -> bool {
    let words = |text: &str| text.trim().chars().filter(|letter| !letter.is_numeric()).collect::<String>();
    words(one) == words(other)
}

pub(super) struct PeekState {
    entries: Vec<HoverEntry>,
    plugin_entries: Vec<HoverEntry>,
    host_entries: Vec<HoverEntry>,
    since: HashMap<SharedString, UrgentWindow>,
    pub(super) seen: Vec<SharedString>,
    targets: targets::Targets,
    pub(super) item_spots: ItemSpots,
    pub(super) pressed_item: Option<(AnyWindowHandle, SharedString)>,
    pressed_line: Option<AnyWindowHandle>,
    hovered_item: Option<SharedString>,
    open: bool,
    armed: bool,
    alt_down: bool,
    card_hovered: bool,
    pub(super) opening: Option<HoverWait>,
    close_at: Option<f64>,
    expand_at: Option<f64>,
    expand_delay_ms: f64,
    rotate_from: f64,
    paused_elapsed: Option<f64>,
    holding_urgent: bool,
    manual_turn: Option<usize>,
    pages: peek::Pages,
    own_seen: Option<usize>,
    wheel: Wheel,
    asked: bool,
}

impl Default for PeekState {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            plugin_entries: Vec::new(),
            host_entries: Vec::new(),
            since: HashMap::new(),
            seen: Vec::new(),
            targets: targets::Targets::default(),
            item_spots: ItemSpots::default(),
            pressed_item: None,
            pressed_line: None,
            hovered_item: None,
            open: false,
            armed: true,
            alt_down: false,
            card_hovered: false,
            opening: None,
            close_at: None,
            expand_at: None,
            expand_delay_ms: 0.0,
            rotate_from: 0.0,
            paused_elapsed: None,
            holding_urgent: false,
            manual_turn: None,
            pages: peek::Pages::default(),
            own_seen: None,
            wheel: Wheel::default(),
            asked: false,
        }
    }
}

impl Island {
    pub fn set_hovers(&mut self, hovers: Vec<HoverEntry>, cx: &mut Context<Self>) {
        self.peek.plugin_entries = hovers;
        self.sync_hover_entries(cx);
    }

    pub fn set_host_hovers(&mut self, hovers: Vec<HoverEntry>, cx: &mut Context<Self>) {
        self.peek.host_entries = hovers;
        self.sync_hover_entries(cx);
    }

    pub(super) fn sync_hover_entries(&mut self, cx: &mut Context<Self>) {
        let mut hovers = Vec::with_capacity(self.peek.host_entries.len() + self.peek.plugin_entries.len() + 1);
        hovers.extend(self.tag_cards());
        hovers.extend(self.missed_cards());
        hovers.extend(self.peek.host_entries.iter().cloned());
        hovers.extend(self.peek.plugin_entries.iter().cloned());
        let at = now(cx);
        let before = self.peek_due_at(at);
        let mut next_since = HashMap::with_capacity(hovers.len());
        for entry in &hovers {
            if super::tags::is_tag(&entry.key)
                || self.desk.lane(&entry.plugin, entry.lane) != Lane::NeedsYou
            {
                continue;
            }
            let lasts = Part::UrgentCard
                .lasts_ms(Lane::NeedsYou, entry.urgent_ms)
                .unwrap_or(0.0);
            let window = match self.peek.since.get(&entry.key) {
                Some(old) if old.matches(entry) => UrgentWindow {
                    until: old.until.min(old.started + lasts),
                    ..old.clone()
                },
                _ => UrgentWindow {
                    started: at,
                    until: at + lasts,
                    title: entry.title.clone(),
                    body: entry.body.clone(),
                },
            };
            next_since.insert(entry.key.clone(), window);
        }
        self.peek.since = next_since;
        self.peek.entries = hovers;
        self.peek_sync(at);
        if self.peek_due_at(at) != before {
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
        self.peek.plugin_entries.retain(|entry| entry.plugin != plugin);
        let at = now(cx);
        let before = self.peek_due_at(at);
        self.peek.entries.retain(|entry| entry.plugin != plugin);
        let kept: Vec<_> = self
            .peek
            .entries
            .iter()
            .map(|entry| entry.key.clone())
            .collect();
        self.peek.since.retain(|key, _| kept.contains(key));
        self.peek_sync(at);
        if self.peek_due_at(at) != before {
            self.refresh_waits(cx);
        }
        self.report_hovers(cx);
    }

    pub(super) fn shows_peek(&self) -> bool {
        self.peek.open && self.can_peek_now()
    }

    fn can_peek_now(&self) -> bool {
        (self.settings.trigger == Trigger::Preview || self.peek.asked)
            && !self.is_open()
            && !self.locked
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
        self.peek.pages.is_paged()
            || !peek::ordered(&candidates, &self.settings.peek).is_empty()
            || self.settings.peek.empty != WhenEmpty::Hide
    }

    pub(super) fn is_entry_urgent(&self, entry: &HoverEntry, at: f64) -> (bool, Option<f64>) {
        if self.desk.lane(&entry.plugin, entry.lane) != Lane::NeedsYou {
            return (false, None);
        }
        let Some(window) = self.peek.since.get(&entry.key) else {
            return (false, None);
        };
        if at < window.until {
            (true, Some(window.until))
        } else {
            (false, None)
        }
    }

    fn sorted_hover_entries(&self, at: f64) -> Vec<&HoverEntry> {
        let order = self.desk.order();
        let mut entries: Vec<&HoverEntry> = self.peek.entries.iter().collect();
        entries.sort_by(|a, b| {
            let rank = |entry: &HoverEntry| {
                let pending_tag =
                    super::tags::is_tag(&entry.key) && entry.lane == Lane::NeedsYou;
                let raw = self.desk.lane(&entry.plugin, entry.lane);
                let urgent = self.is_entry_urgent(entry, at).0;
                let lane = if urgent || pending_tag {
                    Lane::NeedsYou
                } else if raw == Lane::NeedsYou {
                    Lane::Ongoing
                } else {
                    raw
                };
                let place = order
                    .iter()
                    .position(|plugin| plugin == entry.plugin.as_ref())
                    .unwrap_or(order.len());
                let started = urgent
                    .then(|| self.peek.since.get(&entry.key).map(|win| win.started))
                    .flatten();
                (std::cmp::Reverse(lane), place, started)
            };
            let (lane_a, place_a, started_a) = rank(a);
            let (lane_b, place_b, started_b) = rank(b);
            lane_a
                .cmp(&lane_b)
                .then_with(|| place_a.cmp(&place_b))
                .then_with(|| match (started_a, started_b) {
                    (Some(a), Some(b)) => b.total_cmp(&a),
                    _ => std::cmp::Ordering::Equal,
                })
        });
        entries
    }

    fn peek_candidates(&self, at: f64) -> Vec<Peek> {
        self.sorted_hover_entries(at)
            .into_iter()
            .map(|entry| {
                let pending_tag =
                    super::tags::is_tag(&entry.key) && entry.lane == Lane::NeedsYou;
                let items = self
                    .trail
                    .iter()
                    .filter(|trail| trail.plugin == entry.plugin)
                    .map(|trail| trail.key.to_string())
                    .collect();
                Peek {
                    lead: pending_tag || super::missed::is_missed(&entry.key),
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
        let (width, height) = if self.peek.pages.is_paged() {
            self.settings.peek.paged_size(bar_width, bar_height, panel.width)
        } else {
            self.settings.peek.size(bar_width, bar_height, panel.width)
        };
        (width.min(max_width), height.min(max_height))
    }

    fn has_active_urgent(&self, at: f64) -> bool {
        self.peek.entries.iter().any(|entry| {
            !self.settings.peek.hidden.iter().any(|id| id == entry.plugin.as_ref())
                && self.is_entry_urgent(entry, at).0
        })
    }

    fn open_peek_now(&mut self, at: f64) {
        self.peek.opening = None;
        self.peek.close_at = None;
        self.open_glance_page(at);
        self.peek.open = true;
        self.peek.rotate_from = at;
        self.peek.paused_elapsed = None;
        self.peek.holding_urgent = self.has_active_urgent(at);
        self.peek.manual_turn = None;
        self.peek.expand_at = None;
        self.peek.expand_delay_ms = 0.0;
    }

    pub(super) fn close_peek(&mut self, disarm: bool) {
        self.peek.targets.clear();
        self.peek.pressed_item = None;
        self.peek.pressed_line = None;
        self.peek.open = false;
        self.peek.asked = false;
        self.peek.opening = None;
        self.peek.close_at = None;
        self.peek.expand_at = None;
        self.peek.expand_delay_ms = 0.0;
        self.peek.card_hovered = false;
        self.peek.paused_elapsed = None;
        self.peek.holding_urgent = false;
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
        self.sync_peek_expand(at);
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
        if self.peek.open {
            let urgent = self.has_active_urgent(at);
            if urgent || std::mem::replace(&mut self.peek.holding_urgent, false) {
                self.peek.holding_urgent = urgent;
                self.peek.rotate_from = at;
                if self.peek.card_hovered {
                    self.peek.paused_elapsed = Some(0.0);
                }
            }
        }
        if !self.peek.open
            && self.peek.opening.is_none()
            && self.session.is_hovering()
            && self.peek.armed
            && !self.peek.alt_down
        {
            self.peek.opening = Some(HoverWait::Delay(at + self.settings.open_delay_ms));
        }
    }

    pub(super) fn peek_hover(&mut self, inside: bool, at: f64) {
        if !inside {
            self.peek.opening = None;
            self.peek.expand_at = None;
            self.peek.expand_delay_ms = 0.0;
            self.peek.card_hovered = false;
            self.peek.paused_elapsed = None;
            self.peek.hovered_item = None;
            self.peek.armed = true;
            if self.peek.open && self.peek.close_at.is_none() {
                self.peek.close_at = Some(at + self.settings.close_delay_ms.max(0.0));
            }
            return;
        }
        self.peek.close_at = None;
        self.peek_sync(at);
    }

    pub(super) fn peek_moved(&mut self, spot: Option<(f64, f64)>, inside: bool, at: f64) -> bool {
        let in_drawer =
            inside && self.shows_peek() && spot.is_some_and(|spot| self.in_peek_drawer_spot(spot));
        let mut changed = self.set_peek_card_hovered(in_drawer, at);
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
        if inside && self.session.is_hovering() && self.sync_peek_expand(at) {
            changed = true;
        }
        changed
    }

    pub(super) fn peek_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.peek.pressed_item = None;
        self.peek.pressed_line = None;
        let at = event.position;
        if self.in_peek_drawer(at) {
            return;
        }
        self.peek.armed = false;
        if event.button == MouseButton::Left
            && self.face == Face::Peek
            && self.wanted_face() == Face::Peek
            && !self.shows_column()
            && self.painted(window).is_some_and(|frame| frame.bar)
            && self.covers((at.x.into(), at.y.into()))
        {
            if let Some(key) = self.bar_item_at((at.x.into(), at.y.into())) {
                self.peek.pressed_item = Some((window.window_handle(), key));
            } else if self.peek_line_at(at, window, cx) {
                self.peek.pressed_line = Some(window.window_handle());
            }
            if self.peek.pressed_item.is_some() || self.peek.pressed_line.is_some() {
                self.peek.expand_at = None;
                return;
            }
        }
        let had = self.peek.open || self.peek.opening.is_some();
        self.close_peek(true);
        if had {
            self.changed(window, cx);
        }
    }

    pub(super) fn finish_peek_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let line = self.peek.pressed_line.take();
        if let Some(owner) = self.peek.pressed_item.take().map(|(owner, _)| owner).or(line)
            && owner == window.window_handle()
            && self.window.get() == Some(owner)
            && self.shows_peek()
        {
            self.dismiss_peek(window, cx);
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
        let let_go = std::mem::replace(&mut self.peek.alt_down, alt) && !alt;
        if alt {
            let had = self.peek.open || self.peek.opening.is_some();
            if self.session.is_hovering() {
                self.peek.armed = false;
            }
            self.close_peek(true);
            if had {
                self.changed(window, cx);
            }
            self.cancel_blocked_hover();
        } else if let_go && self.settings.trigger == Trigger::Hover && self.face == Face::Bar && self.session.is_hovering() {
            self.pointer(false, window, cx);
            self.pointer(true, window, cx);
        }
    }

    pub(super) fn hears_alt(&mut self, alt: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.peek.alt_down != alt {
            self.set_alt_down(alt, window, cx);
        }
    }

    pub(super) fn holds_back(&self) -> bool {
        self.peek.alt_down && self.face == Face::Bar && !self.is_open()
    }

    pub(super) fn peek_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = now(cx);
        if let Some(due) = self.peek.opening.and_then(HoverWait::due_at)
            && at >= due
        {
            if self.hover_blocked() || !self.can_peek(at) {
                self.close_peek(false);
            } else if let Some(wait) = self.aim_wait() {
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
        self.sync_peek_expand(at);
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
            .filter(|entry| !self.settings.peek.hidden.iter().any(|id| id == entry.plugin.as_ref()))
            .filter_map(|entry| self.is_entry_urgent(entry, at).1)
            .min_by(f64::total_cmp);
        let rotate_due = self.shows_peek().then(|| {
            let chosen = self.choose_peeks(at, app_kit::Lang::En);
            let together = self.cards_together();
            let turns = chosen.ordered.len().div_ceil(together);
            let urgent = chosen.ordered.first().is_some_and(|card| card.urgent);
            if self.peek.pages.is_paged() {
                None
            } else if chosen.ordered.is_empty() {
                (self.settings.peek.empty != WhenEmpty::Hide)
                    .then(|| day_clock(at, self.host.utc_offset_minutes() * 60).next_minute_ms)
            } else if turns > 1
                && self.settings.peek.rotates
                && !urgent
                && !self.peek.card_hovered
                && !chosen.matched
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
}

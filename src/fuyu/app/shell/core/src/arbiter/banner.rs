use std::collections::BTreeMap;

use super::{
    attention::Cause,
    lane::{Claim, Lane, Tie},
    limits::{BODY_MAX, BUTTON_MAX, BUTTONS_MAX, REQUEST_BUTTONS_MAX, TITLE_MAX, cut},
};
use crate::open::focus::{CARD_HOVER_MAX_MS, card_stays};

pub const USUAL_MS: f64 = 5_000.0;
pub const LONGEST_MS: f64 = 15_000.0;
pub const QUIET_LEAVES_MS: f64 = 3_000.0;
pub const PER_PLUGIN: usize = 50;
pub const AWAY_NON_STAYING_MAX: usize = 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Room {
    #[default]
    Open,
    Covered,
    Gone,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Banner {
    pub revision: u64,
    pub plugin: String,
    pub id: String,
    pub lane: Lane,
    pub cause: Cause,
    pub stack: Option<String>,
    pub title: String,
    pub body: String,
    pub icon: Option<String>,
    pub buttons: Vec<Button>,
    pub has_view: bool,
    pub sealed: bool,
    pub lasts_ms: Option<f64>,
    pub expires_at: Option<f64>,
    pub near_pointer: bool,
    pub window: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Button {
    pub action: String,
    pub label: String,
    pub delay_ms: u32,
    pub danger: bool,
    pub primary: bool,
    pub after_reading: bool,
    pub disabled: bool,
    pub busy: bool,
    pub confirm: String,
    pub shortcut: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    Expired,
    Dismissed,
    Acted,
    Withdrawn,
    HandedBack,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    Shown(Banner),
    Closed(Banner, Closed),
}

#[derive(Clone, Debug, PartialEq)]
struct Waiting {
    banner: Banner,
    arrived: f64,
    asked: bool,
    parked: bool,
    leaves_at: Option<f64>,
}

impl Waiting {
    fn may_show(&self, room: Room) -> bool {
        !self.parked && self.banner.on_island(room)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Clock {
    until: Option<f64>,
    hovered_since: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
struct Shown {
    plugin: String,
    id: String,
    clock: Clock,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Queue {
    waiting: Vec<Waiting>,
    shown: Option<Shown>,
    room: Room,
    quiet: bool,
    arrivals: f64,
}

impl Button {
    pub fn travels(&self) -> bool {
        !self.disabled && !self.busy && self.confirm.is_empty() && !self.danger && !self.after_reading && self.delay_ms == 0
    }
}

impl Banner {
    pub fn cleaned(mut self) -> Self {
        self.title = cut(&self.title, TITLE_MAX);
        self.body = cut(&self.body, BODY_MAX);
        if self.cause == Cause::NeedsAnswer
            && (self.lane != Lane::NeedsYou || (self.buttons.is_empty() && !self.has_view))
        {
            self.cause = Cause::Plugin;
        }
        let wide_buttons = self.is_request() || (self.lane == Lane::NeedsYou && self.has_view);
        self.buttons.truncate(if wide_buttons {
            REQUEST_BUTTONS_MAX
        } else {
            BUTTONS_MAX
        });
        for button in &mut self.buttons {
            button.label = cut(&button.label, BUTTON_MAX);
        }
        self
    }

    pub fn is(&self, plugin: &str, id: &str) -> bool {
        self.plugin == plugin && self.id == id
    }

    pub fn stays(&self) -> bool {
        self.lane == Lane::NeedsYou
    }

    pub fn is_request(&self) -> bool {
        self.sealed || (self.cause == Cause::NeedsAnswer && self.has_view)
    }

    pub fn travels(&self) -> bool {
        !self.is_request()
            && (self.stays() || !self.buttons.is_empty() || matches!(self.cause, Cause::Timer | Cause::Source(_)))
    }

    pub fn on_island(&self, room: Room) -> bool {
        match room {
            Room::Open => true,
            Room::Covered => !self.travels(),
            Room::Gone => false,
        }
    }

    fn lasts(&self) -> Option<f64> {
        let asked = self
            .lasts_ms
            .filter(|asked| asked.is_finite() && *asked > 0.0)
            .unwrap_or(USUAL_MS);
        (!self.stays()).then(|| asked.min(LONGEST_MS))
    }

    fn stacks_with(&self, other: &Self) -> bool {
        self.stack.is_some() && self.plugin == other.plugin && self.stack == other.stack
    }
}

impl Queue {
    pub fn room(&self) -> Room {
        self.room
    }

    pub fn shown(&self) -> Option<&Banner> {
        let shown = self.shown.as_ref()?;
        self.banner(&shown.plugin, &shown.id)
    }

    pub fn banner(&self, plugin: &str, id: &str) -> Option<&Banner> {
        self.waiting
            .iter()
            .find(|waiting| waiting.banner.is(plugin, id))
            .map(|waiting| &waiting.banner)
    }

    pub(crate) fn travels_in_order(&self) -> Vec<&Banner> {
        let mut list: Vec<&Waiting> = self
            .waiting
            .iter()
            .filter(|waiting| waiting.banner.travels())
            .collect();
        list.sort_by(|a, b| a.arrived.total_cmp(&b.arrived));
        list.into_iter().map(|waiting| &waiting.banner).collect()
    }

    pub fn stack(&self) -> Vec<&Banner> {
        let Some(shown) = self.shown() else {
            return Vec::new();
        };
        self.waiting
            .iter()
            .filter(|waiting| waiting.may_show(self.room))
            .map(|waiting| &waiting.banner)
            .filter(|banner| banner.is(&shown.plugin, &shown.id) || banner.stacks_with(shown))
            .collect()
    }

    pub fn more(&self) -> usize {
        if self.quiet || self.shown().is_none() {
            return 0;
        }
        let on_island = self
            .waiting
            .iter()
            .filter(|waiting| waiting.may_show(self.room))
            .count();
        on_island.saturating_sub(self.stack().len())
    }

    pub fn position(&self, plugin: &str, id: &str) -> Option<usize> {
        self.waiting
            .iter()
            .position(|waiting| waiting.banner.is(plugin, id))
    }

    pub fn count(&self, plugin: &str) -> usize {
        let of_plugin = |waiting: &&Waiting| waiting.banner.plugin == plugin;
        self.waiting.iter().filter(of_plugin).count()
    }

    pub fn non_staying_count(&self, plugin: &str) -> usize {
        self.waiting
            .iter()
            .filter(|waiting| waiting.banner.plugin == plugin && !waiting.banner.stays())
            .count()
    }

    pub fn joins_open_stack(&self, banner: &Banner) -> bool {
        banner.on_island(self.room) && self.shown().is_some_and(|shown| banner.stacks_with(shown))
    }

    pub fn is_quiet(&self) -> bool {
        self.quiet
    }

    pub fn put(&mut self, banner: Banner, order: &[String], now: f64) -> Vec<Told> {
        let is_shown = self
            .shown
            .as_ref()
            .is_some_and(|shown| banner.is(&shown.plugin, &shown.id));
        let at = self.position(&banner.plugin, &banner.id);
        if at.is_some_and(|at| self.waiting[at].banner == banner) {
            return Vec::new();
        }
        if at.is_none_or(|at| self.waiting[at].banner.lane < banner.lane) {
            for waiting in &mut self.waiting {
                waiting.asked &= waiting.banner.lane >= banner.lane;
            }
        }
        match at {
            Some(index) => {
                if is_shown {
                    if banner.on_island(self.room)
                        && (!self.quiet || banner.is_request())
                        && let Some(shown) = &mut self.shown
                    {
                        if !self.quiet {
                            shown.clock.until = banner.lasts().map(|lasts| now + lasts);
                        }
                    } else {
                        self.shown = None;
                    }
                }
                let kept = &mut self.waiting[index];
                kept.leaves_at = kept.leaves_at.filter(|_| !banner.stays());
                kept.parked &= banner.stays() || kept.leaves_at.is_some();
                self.waiting[index].banner = banner;
            }
            None => {
                self.arrivals += 1.0;
                self.waiting.push(Waiting {
                    banner,
                    arrived: self.arrivals,
                    asked: false,
                    parked: false,
                    leaves_at: None,
                });
            }
        }
        let mut told = self.trim_away();
        told.extend(self.settle(order, now));
        told
    }

    pub fn ask_for(&mut self, plugin: &str, id: &str, order: &[String], now: f64) -> Vec<Told> {
        if self.position(plugin, id).is_none() {
            return Vec::new();
        }
        for waiting in &mut self.waiting {
            waiting.asked = waiting.banner.is(plugin, id);
            waiting.parked &= !waiting.asked;
            waiting.leaves_at = waiting.leaves_at.filter(|_| waiting.parked);
        }
        self.settle(order, now)
    }

    pub fn park(&mut self, plugin: &str, id: &str, leaves_at: Option<f64>, order: &[String], now: f64) -> Vec<Told> {
        let Some(at) = self.position(plugin, id) else { return Vec::new() };
        let leaves_at = leaves_at.filter(|_| !self.waiting[at].banner.stays());
        if leaves_at.is_none() && !self.waiting[at].banner.stays() {
            return Vec::new();
        }
        self.waiting[at].parked = true;
        self.waiting[at].leaves_at = leaves_at;
        self.waiting[at].asked = false;
        self.settle(order, now)
    }

    pub fn next_deadline(&self) -> Option<f64> {
        if self.quiet || self.room != Room::Open {
            return None;
        }
        self.waiting.iter()
            .filter(|waiting| waiting.banner.stays())
            .filter_map(|waiting| waiting.banner.expires_at)
            .min_by(f64::total_cmp)
    }

    pub fn hold_parked(&mut self, plugin: &str, id: &str, least: f64) {
        if let Some(at) = self.position(plugin, id)
            && let Some(leaves) = &mut self.waiting[at].leaves_at
        {
            *leaves = leaves.max(least);
        }
    }

    fn leaves_next(&self) -> Option<f64> {
        if self.quiet || self.room != Room::Open {
            return None;
        }
        self.waiting.iter().filter_map(|waiting| waiting.leaves_at).min_by(f64::total_cmp)
    }

    fn let_parked_go(&mut self, now: f64) -> Vec<Told> {
        let mut told = Vec::new();
        while self.leaves_next().is_some_and(|due| now >= due) {
            let due = |waiting: &Waiting| waiting.leaves_at.is_some_and(|leaves| now >= leaves);
            let Some(at) = self.waiting.iter().position(due) else { break };
            told.push(Told::Closed(self.remove(at), Closed::Expired));
        }
        told
    }

    pub fn parked(&self) -> impl Iterator<Item = &Banner> {
        let away = self.quiet || self.room != Room::Open;
        self.waiting.iter().filter(move |waiting| waiting.parked && !away).map(|waiting| &waiting.banner)
    }

    pub(super) fn rekey(&mut self, plugin: &str, old_id: &str, new_id: &str) -> Option<Banner> {
        if self.position(plugin, new_id).is_some() {
            return None;
        }
        let index = self.position(plugin, old_id)?;
        let old = self.waiting[index].banner.clone();
        self.waiting[index].banner.id = new_id.to_owned();
        self.waiting[index].banner.title.clear();
        self.waiting[index].banner.body.clear();
        if self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.plugin == plugin && shown.id == old_id)
        {
            self.shown = None;
        }
        Some(old)
    }

    pub fn take(
        &mut self,
        plugin: &str,
        id: &str,
        why: Closed,
        order: &[String],
        now: f64,
    ) -> Vec<Told> {
        let Some(index) = self.position(plugin, id) else {
            return Vec::new();
        };
        let mut told = vec![Told::Closed(self.remove(index), why)];
        told.extend(self.settle(order, now));
        told
    }

    pub fn clear(&mut self, plugin: &str, order: &[String], now: f64) -> Vec<Told> {
        self.take_all(Closed::Withdrawn, order, now, |banner| {
            banner.plugin == plugin
        })
    }

    pub(super) fn panel_until(&mut self, until: f64) {
        if let Some(shown) = &mut self.shown && shown.clock.until.is_some() {
            shown.clock.until = Some(until);
        }
    }

    pub fn hover(&mut self, inside: bool, now: f64) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        let clock = &mut shown.clock;
        if inside {
            clock.hovered_since.get_or_insert(now);
        } else if let Some(since) = clock.hovered_since.take()
            && let Some(until) = &mut clock.until
        {
            let hovered = (now - since).min(CARD_HOVER_MAX_MS);
            *until = (*until + hovered).max(now + 1.0);
        }
    }

    pub fn set_room(
        &mut self,
        room: Room,
        was_seen: impl Fn(&Banner) -> bool,
        order: &[String],
        now: f64,
    ) -> Vec<Told> {
        if room == self.room {
            return Vec::new();
        }
        self.room = room;
        let mut told = Vec::new();
        match room {
            Room::Gone => {
                let mut closed = Vec::new();
                for index in (0..self.waiting.len()).rev() {
                    let banner = &self.waiting[index].banner;
                    let why = if banner.is_request() {
                        Some(Closed::HandedBack)
                    } else if !banner.travels() {
                        Some(Closed::Expired)
                    } else {
                        None
                    };
                    if let Some(why) = why {
                        closed.push(Told::Closed(self.remove(index), why));
                    }
                }
                closed.reverse();
                told.extend(closed);
                self.shown = None;
                told.extend(self.trim_away());
            }
            Room::Covered => {
                if self
                    .shown()
                    .is_some_and(|banner| !banner.on_island(Room::Covered))
                {
                    self.shown = None;
                }
                told.extend(self.trim_away());
                told.extend(self.settle(order, now));
            }
            Room::Open => {
                if !self.quiet {
                    told.extend(self.expire_seen(&was_seen));
                    told.extend(self.settle(order, now));
                }
            }
        }
        told
    }

    pub fn set_quiet(
        &mut self,
        quiet: bool,
        was_seen: impl Fn(&Banner) -> bool,
        order: &[String],
        now: f64,
    ) -> Vec<Told> {
        if quiet == self.quiet {
            return Vec::new();
        }
        self.quiet = quiet;
        if !quiet {
            let mut told = Vec::new();
            if self.room == Room::Open {
                told.extend(self.expire_seen(&was_seen));
            }
            let lasts = self.shown().and_then(Banner::lasts);
            if let Some(shown) = &mut self.shown {
                shown.clock.until = lasts.map(|lasts| now + lasts);
            }
            told.extend(self.settle(order, now));
            return told;
        }
        let keeps = self
            .shown()
            .is_some_and(|shown| shown.is_request() && self.room != Room::Gone);
        if keeps {
            if let Some(shown) = &mut self.shown {
                shown.clock = Clock {
                    until: Some(now + QUIET_LEAVES_MS),
                    hovered_since: None,
                };
            }
        } else {
            self.shown = None;
        }
        let kept = self
            .shown
            .as_ref()
            .map(|shown| (shown.plugin.clone(), shown.id.clone()));
        self.take_all(Closed::HandedBack, order, now, |banner| {
            banner.is_request()
                && kept
                    .as_ref()
                    .is_none_or(|(plugin, id)| !banner.is(plugin, id))
        })
    }

    pub fn due_at(&self) -> Option<f64> {
        self.shown_until().into_iter().chain(self.leaves_next()).min_by(f64::total_cmp)
    }

    fn shown_until(&self) -> Option<f64> {
        let clock = self.shown.as_ref()?.clock;
        let until = clock.until?;
        Some(match clock.hovered_since {
            Some(since) if !self.quiet => until.max(since + CARD_HOVER_MAX_MS),
            _ => until,
        })
    }

    pub fn tick(&mut self, order: &[String], now: f64) -> Vec<Told> {
        let mut told = self.let_parked_go(now);
        told.extend(self.tick_shown(order, now));
        told
    }

    fn tick_shown(&mut self, order: &[String], now: f64) -> Vec<Told> {
        let Some(shown) = self
            .shown
            .as_ref()
            .filter(|shown| shown.clock.until.is_some())
        else {
            return Vec::new();
        };
        let clock = shown.clock;
        let held = !self.quiet
            && clock
                .hovered_since
                .is_some_and(|since| card_stays(true, since, now));
        if held || clock.until.is_some_and(|until| now < until) {
            return Vec::new();
        }
        let (plugin, id) = (shown.plugin.clone(), shown.id.clone());
        let why = if self.quiet {
            Closed::HandedBack
        } else {
            Closed::Expired
        };
        let Some(index) = self.position(&plugin, &id) else {
            self.shown = None;
            return Vec::new();
        };
        let mut told = vec![Told::Closed(self.remove(index), why)];
        told.extend(self.settle(order, now));
        told
    }

    fn remove(&mut self, index: usize) -> Banner {
        let banner = self.waiting.remove(index).banner;
        if self
            .shown
            .as_ref()
            .is_some_and(|shown| banner.is(&shown.plugin, &shown.id))
        {
            self.shown = None;
        }
        banner
    }

    fn expire_seen(&mut self, was_seen: impl Fn(&Banner) -> bool) -> Vec<Told> {
        let mut closed = Vec::new();
        for index in (0..self.waiting.len()).rev() {
            let Waiting { banner, asked, .. } = &self.waiting[index];
            if !asked && !banner.stays() && was_seen(banner) {
                closed.push(Told::Closed(self.remove(index), Closed::Expired));
            }
        }
        closed.reverse();
        closed
    }

    fn trim_away(&mut self) -> Vec<Told> {
        if self.room == Room::Open {
            return Vec::new();
        }
        let mut counts = BTreeMap::<String, Vec<(f64, usize)>>::new();
        for (index, waiting) in self.waiting.iter().enumerate() {
            if !waiting.banner.stays() {
                counts
                    .entry(waiting.banner.plugin.clone())
                    .or_default()
                    .push((waiting.arrived, index));
            }
        }
        let mut drop_indices: Vec<(f64, usize)> = Vec::new();
        for mut list in counts.into_values() {
            if list.len() > AWAY_NON_STAYING_MAX {
                list.sort_by(|a, b| a.0.total_cmp(&b.0));
                let extra = list.len() - AWAY_NON_STAYING_MAX;
                drop_indices.extend(list.into_iter().take(extra));
            }
        }
        if drop_indices.is_empty() {
            return Vec::new();
        }
        drop_indices.sort_by_key(|&(_, index)| std::cmp::Reverse(index));
        let mut removed: Vec<(f64, Banner)> = drop_indices
            .into_iter()
            .map(|(arrived, index)| (arrived, self.remove(index)))
            .collect();
        removed.sort_by(|a, b| a.0.total_cmp(&b.0));
        removed
            .into_iter()
            .map(|(_, banner)| Told::Closed(banner, Closed::Expired))
            .collect()
    }

    pub(super) fn take_all(
        &mut self,
        why: Closed,
        order: &[String],
        now: f64,
        which: impl Fn(&Banner) -> bool,
    ) -> Vec<Told> {
        let mut told = Vec::new();
        for index in (0..self.waiting.len()).rev() {
            if which(&self.waiting[index].banner) {
                told.push(Told::Closed(self.remove(index), why));
            }
        }
        told.reverse();
        told.extend(self.settle(order, now));
        told
    }

    fn settle(&mut self, order: &[String], now: f64) -> Vec<Told> {
        if self.quiet {
            return Vec::new();
        }
        let first = |a: &Waiting, b: &Waiting| {
            let by_claim = a.claim().compare(&b.claim(), order, Tie::FirstStays);
            b.asked.cmp(&a.asked).then(by_claim)
        };
        let weight = |waiting: &Waiting| (waiting.asked, waiting.banner.lane);
        if let Some(current) = &self.shown {
            if let Some(at) = self.position(&current.plugin, &current.id)
                && self.waiting[at].may_show(self.room)
            {
                if at != 0 {
                    let kept = self.waiting.remove(at);
                    self.waiting.insert(0, kept);
                }
                self.waiting[1..].sort_by(first);
                let shown = weight(&self.waiting[0]);
                let preempted = self.waiting[1..].iter().any(|waiting| {
                    waiting.may_show(self.room) && weight(waiting) > shown
                });
                if !preempted {
                    return Vec::new();
                }
            } else {
                self.shown = None;
            }
        }
        self.waiting.sort_by(first);
        let Some(at) = self
            .waiting
            .iter()
            .position(|waiting| waiting.may_show(self.room))
        else {
            self.shown = None;
            return Vec::new();
        };
        if at != 0 {
            let chosen = self.waiting.remove(at);
            self.waiting.insert(0, chosen);
        }
        let next = self.waiting[0].banner.clone();
        self.shown = Some(Shown {
            plugin: next.plugin.clone(),
            id: next.id.clone(),
            clock: Clock {
                until: next.lasts().map(|lasts| now + lasts),
                hovered_since: None,
            },
        });
        vec![Told::Shown(next)]
    }
}

impl Waiting {
    fn claim(&self) -> Claim<'_> {
        Claim {
            plugin: &self.banner.plugin,
            lane: self.banner.lane,
            claimed_at: self.arrived,
            updated_at: self.arrived,
        }
    }
}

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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Banner {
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
    pub lasts_ms: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Button {
    pub action: String,
    pub label: String,
    pub delay_ms: u32,
    pub danger: bool,
    pub primary: bool,
    pub after_reading: bool,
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
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Clock {
    until: Option<f64>,
    hovered_since: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Queue {
    waiting: Vec<Waiting>,
    clock: Option<Clock>,
    quiet: bool,
    arrivals: f64,
}

impl Banner {
    pub fn cleaned(mut self) -> Self {
        self.title = cut(&self.title, TITLE_MAX);
        self.body = cut(&self.body, BODY_MAX);
        let is_request = self.lane == Lane::NeedsYou && self.has_view;
        self.buttons.truncate(if is_request {
            REQUEST_BUTTONS_MAX
        } else {
            BUTTONS_MAX
        });
        for button in &mut self.buttons {
            button.label = cut(&button.label, BUTTON_MAX);
        }
        if self.cause == Cause::NeedsAnswer
            && (self.lane != Lane::NeedsYou || (self.buttons.is_empty() && !self.has_view))
        {
            self.cause = Cause::Plugin;
        }
        self
    }

    pub fn is(&self, plugin: &str, id: &str) -> bool {
        self.plugin == plugin && self.id == id
    }

    pub fn stays(&self) -> bool {
        self.lane == Lane::NeedsYou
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
    pub fn shown(&self) -> Option<&Banner> {
        self.clock?;
        self.waiting.first().map(|waiting| &waiting.banner)
    }

    pub fn stack(&self) -> Vec<&Banner> {
        let Some(shown) = self.shown() else {
            return Vec::new();
        };
        let banners = self.waiting.iter().map(|waiting| &waiting.banner);
        banners
            .enumerate()
            .filter(|(index, banner)| *index == 0 || banner.stacks_with(shown))
            .map(|(_, banner)| banner)
            .collect()
    }

    pub fn more(&self) -> usize {
        self.waiting.len() - self.stack().len()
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

    pub fn joins_open_stack(&self, banner: &Banner) -> bool {
        self.shown().is_some_and(|shown| banner.stacks_with(shown))
    }

    pub fn is_quiet(&self) -> bool {
        self.quiet
    }

    pub fn put(&mut self, banner: Banner, order: &[String], now: f64) -> Vec<Told> {
        match self.position(&banner.plugin, &banner.id) {
            Some(index) => {
                if let Some(clock) = self.clock.as_mut().filter(|_| index == 0) {
                    clock.until = banner.lasts().map(|lasts| now + lasts);
                }
                self.waiting[index].banner = banner;
            }
            None => {
                self.arrivals += 1.0;
                self.waiting.push(Waiting {
                    banner,
                    arrived: self.arrivals,
                });
            }
        }
        self.settle(order, now)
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

    pub fn hover(&mut self, inside: bool, now: f64) {
        let Some(clock) = &mut self.clock else {
            return;
        };
        if inside {
            clock.hovered_since.get_or_insert(now);
        } else if let Some(since) = clock.hovered_since.take()
            && let Some(until) = &mut clock.until
        {
            let hovered = (now - since).min(CARD_HOVER_MAX_MS);
            *until = (*until + hovered).max(now + 1.0);
        }
    }

    pub fn set_quiet(&mut self, quiet: bool, order: &[String], now: f64) -> Vec<Told> {
        if quiet == self.quiet {
            return Vec::new();
        }
        self.quiet = quiet;
        if !quiet {
            let lasts = self.shown().and_then(Banner::lasts);
            if let Some(clock) = &mut self.clock {
                clock.until = lasts.map(|lasts| now + lasts);
            }
            return self.settle(order, now);
        }
        let keeps = self
            .shown()
            .is_some_and(|shown| shown.cause == Cause::NeedsAnswer);
        if keeps {
            self.clock = Some(Clock {
                until: Some(now + QUIET_LEAVES_MS),
                hovered_since: None,
            });
        } else {
            self.clock = None;
        }
        let shown = self.shown().map(|shown| shown.id.clone());
        self.take_all(Closed::HandedBack, order, now, |banner| {
            banner.cause == Cause::NeedsAnswer && Some(&banner.id) != shown.as_ref()
        })
    }

    pub fn due_at(&self) -> Option<f64> {
        let clock = self.clock?;
        let until = clock.until?;
        Some(match clock.hovered_since {
            Some(since) if !self.quiet => until.max(since + CARD_HOVER_MAX_MS),
            _ => until,
        })
    }

    pub fn tick(&mut self, order: &[String], now: f64) -> Vec<Told> {
        let Some(clock) = self.clock.filter(|clock| clock.until.is_some()) else {
            return Vec::new();
        };
        let held = !self.quiet
            && clock
                .hovered_since
                .is_some_and(|since| card_stays(true, since, now));
        if held || clock.until.is_some_and(|until| now < until) {
            return Vec::new();
        }
        let why = if self.quiet {
            Closed::HandedBack
        } else {
            Closed::Expired
        };
        let mut told = vec![Told::Closed(self.remove(0), why)];
        told.extend(self.settle(order, now));
        told
    }

    fn remove(&mut self, index: usize) -> Banner {
        if index == 0 {
            self.clock = None;
        }
        self.waiting.remove(index).banner
    }

    fn take_all(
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
        let first =
            |a: &Waiting, b: &Waiting| a.claim().compare(&b.claim(), order, Tie::FirstStays);
        if self.clock.is_some() {
            self.waiting[1..].sort_by(first);
            let shown = self.waiting[0].banner.lane;
            if !self.waiting[1..]
                .iter()
                .any(|waiting| waiting.banner.lane > shown)
            {
                return Vec::new();
            }
        }
        self.waiting.sort_by(first);
        let Some(next) = self.waiting.first().map(|waiting| waiting.banner.clone()) else {
            return Vec::new();
        };
        self.clock = Some(Clock {
            until: next.lasts().map(|lasts| now + lasts),
            hovered_since: None,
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

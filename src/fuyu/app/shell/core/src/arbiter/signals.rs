use std::collections::BTreeMap;

use super::{
    banner::{Banner, Closed},
    desk::Desk,
    gate::{Gate, Merge, TINT_GAP_MS, Writes},
    lane::{Lane, Tie},
    limits::{Part, Tone},
    notices::Notices,
    slot::Slot,
};

#[derive(Clone, Debug, PartialEq)]
struct Mark {
    id: String,
    lane: Lane,
    tone: Tone,
    lasts: Option<f64>,
    glow: bool,
    tint: bool,
}

struct Owner {
    writes: Writes,
    merge: Merge,
    waiting: Option<Mark>,
    tint: Gate<Tone>,
    tinted: Option<Mark>,
}

impl Default for Owner {
    fn default() -> Self {
        Self {
            writes: Writes::default(),
            merge: Merge::default(),
            waiting: None,
            tint: Gate::new(TINT_GAP_MS),
            tinted: None,
        }
    }
}

pub struct Signals {
    owners: BTreeMap<String, Owner>,
    glow: Slot<Mark>,
    tint: Slot<Mark>,
}

impl Default for Signals {
    fn default() -> Self {
        Self {
            owners: BTreeMap::new(),
            glow: Slot::new(Tie::NewestFirst),
            tint: Slot::new(Tie::FirstStays),
        }
    }
}

impl Signals {
    pub fn offer(&mut self, banner: &Banner, tone: Tone, settings: &Notices, now: f64) {
        let route = settings.route(&banner.plugin, &banner.id);
        if banner.lane == Lane::Ambient || !(route.glow || route.tint) {
            return;
        }
        let owner = self.owners.entry(banner.plugin.clone()).or_default();
        let mark = Mark {
            id: banner.id.clone(),
            lane: banner.lane,
            tone,
            lasts: banner.lasts_ms,
            glow: route.glow,
            tint: route.tint,
        };
        if owner.waiting.as_ref() != Some(&mark) && owner.writes.allow(now).is_ok() {
            owner.waiting = Some(mark);
            owner.merge.changed(now);
        }
    }

    pub fn close(&mut self, banner: &Banner, why: Closed) {
        let plugin = &banner.plugin;
        if let Some(owner) = self.owners.get_mut(plugin) {
            owner.waiting.take_if(|mark| mark.id == banner.id);
            owner.tinted.take_if(|mark| mark.id == banner.id);
        }
        let keep = |id: &str, mark: &Mark| !banner.is(id, &mark.id);
        self.tint.retain(keep);
        if why != Closed::Expired {
            self.glow.retain(keep);
        }
    }

    pub fn stop(&mut self, plugin: &str) {
        self.owners.remove(plugin);
        self.glow.clear(plugin);
        self.tint.clear(plugin);
    }

    pub fn tick(&mut self, desk: &Desk, settings: &Notices, now: f64) {
        self.glow.sweep(now);
        self.tint.sweep(now);
        let allowed = |plugin: &str, mark: &Mark| {
            desk.may_light(plugin) && !settings.wishes.sources_off.contains(&(plugin.to_owned(), mark.id.clone()))
        };
        self.glow.retain(|plugin, mark| allowed(plugin, mark) && settings.route(plugin, &mark.id).glow);
        self.tint.retain(|plugin, mark| allowed(plugin, mark) && settings.route(plugin, &mark.id).tint);
        for (plugin, owner) in &mut self.owners {
            if !desk.may_light(plugin) {
                owner.waiting = None;
                owner.tinted = None;
            }
            if owner.merge.tick(now)
                && let Some(mark) = owner.waiting.take().filter(|mark| allowed(plugin, mark))
            {
                let route = settings.route(plugin, &mark.id);
                if route.glow && mark.glow {
                    let lasts = Part::Glow.lasts_ms(mark.lane, mark.lasts);
                    self.glow.put(plugin, mark.lane, mark.clone(), lasts, now);
                }
                if route.tint && mark.tint {
                    owner.tint.ask(Some(mark.tone), false, now);
                    owner.tinted = Some(mark);
                }
            }
            owner.tint.tick(false, now);
            if let Some(mark) = &owner.tinted {
                if !allowed(plugin, mark) || !settings.route(plugin, &mark.id).tint {
                    owner.tinted = None;
                } else if owner.tint.shown() == Some(&mark.tone) {
                    let lasts = Part::Tint.lasts_ms(mark.lane, mark.lasts);
                    self.tint.put(plugin, mark.lane, mark.clone(), lasts, now);
                    owner.tinted = None;
                }
            }
        }
    }

    pub fn due_at(&self) -> Option<f64> {
        self.owners.values()
            .flat_map(|owner| [owner.merge.due_at(), owner.tint.due_at()])
            .chain([self.glow.next_due(), self.tint.next_due()])
            .flatten()
            .min_by(f64::total_cmp)
    }

    pub fn colors(&self, desk: &Desk, now: f64) -> (Option<Tone>, Option<Tone>) {
        let winner = |slot: &Slot<Mark>| {
            slot.winner(desk.order(), |plugin, lane| desk.lane(plugin, lane), now)
                .filter(|(plugin, _)| desk.may_light(plugin))
                .map(|(_, mark)| mark.tone)
        };
        (winner(&self.glow), winner(&self.tint))
    }
}

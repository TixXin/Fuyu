use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{
    attention::{Attention, Cause, Demotion, EXPAND_MAX_MS, FLASH_MAX_MS, Interrupt, Refused},
    banner::{AWAY_NON_STAYING_MAX, Banner, Closed, PER_PLUGIN, Queue, Room, Told},
    hold::Stays,
    lane::Lane,
    outlet::{Errand, Outlet},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Switches {
    pub interrupts: bool,
    pub lights: bool,
    pub busy: bool,
    pub holds: bool,
}

impl Default for Switches {
    fn default() -> Self {
        Self {
            interrupts: true,
            lights: true,
            busy: true,
            holds: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wishes {
    pub order: Vec<String>,
    pub switches: BTreeMap<String, Switches>,
    pub sources_on: BTreeSet<(String, String)>,
    pub sources_off: BTreeSet<(String, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reply {
    Shown,
    Queued { ahead: usize },
    Nowhere,
    Refused(Refused),
}

pub const PULLED_MS: f64 = 30_000.0;

#[derive(Clone, Debug, PartialEq)]
struct Pulled {
    plugin: String,
    cause: Cause,
    at: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Desk {
    wishes: Wishes,
    attention: BTreeMap<String, Attention>,
    banners: Queue,
    outlet: Outlet,
    pulled: Option<Pulled>,
    stays: Stays,
    busy: BTreeSet<String>,
}

impl Desk {
    pub fn new(wishes: Wishes, demoted: impl IntoIterator<Item = (String, Demotion)>) -> Self {
        Self {
            wishes,
            attention: demoted
                .into_iter()
                .map(|(plugin, demotion)| (plugin, Attention::demoted(demotion)))
                .collect(),
            banners: Queue::default(),
            outlet: Outlet::default(),
            pulled: None,
            stays: Stays::default(),
            busy: BTreeSet::new(),
        }
    }

    pub fn banners(&self) -> &Queue {
        &self.banners
    }

    pub fn room(&self) -> Room {
        self.banners.room()
    }

    pub fn order(&self) -> &[String] {
        &self.wishes.order
    }

    pub fn set_wishes(&mut self, wishes: Wishes) {
        self.wishes = wishes;
        let switches = &self.wishes.switches;
        self.stays
            .enforce(|plugin| switches.get(plugin).copied().unwrap_or_default().holds);
    }

    pub fn apply_wishes(&mut self, wishes: Wishes, now: f64) -> Vec<Told> {
        self.set_wishes(wishes);
        self.enforce_wishes(now)
    }

    pub fn enforce_wishes(&mut self, now: f64) -> Vec<Told> {
        let switches = &self.wishes.switches;
        self.stays
            .enforce(|plugin| switches.get(plugin).copied().unwrap_or_default().holds);
        self.stays.tick(now);
        let wishes = &self.wishes;
        let attention = &self.attention;
        let told = self.banners.take_all(Closed::Withdrawn, &wishes.order, now, |banner| {
            is_forbidden(wishes, attention, &banner.plugin, &banner.id, &banner.cause)
        });
        let told: Vec<_> = told.into_iter().map(|item| match item {
            Told::Closed(banner, _) if banner.is_request() => Told::Closed(banner, Closed::HandedBack),
            other => other,
        }).collect();
        self.outlet.heard(&told);
        told
    }

    pub fn forbids(&self, banner: &Banner) -> bool {
        banner.lane == Lane::Ambient
            || self.forbids_source(&banner.plugin, &banner.id, &banner.cause)
    }

    pub fn forbids_source(&self, plugin: &str, id: &str, cause: &Cause) -> bool {
        is_forbidden(&self.wishes, &self.attention, plugin, id, cause)
    }

    pub fn set_room(&mut self, room: Room, now: f64) -> Vec<Told> {
        match (self.room(), room) {
            (Room::Open, Room::Covered) => self.outlet.covered(),
            (_, Room::Open) => self.outlet.opened(),
            _ => {}
        }
        let outlet = &self.outlet;
        let told = self.banners.set_room(
            room,
            |banner| outlet.was_seen(banner),
            &self.wishes.order,
            now,
        );
        self.outlet.heard(&told);
        self.outlet.prune(&self.banners, now);
        told
    }

    pub fn is_quiet(&self) -> bool {
        self.banners.is_quiet()
    }

    pub fn switches(&self, plugin: &str) -> Switches {
        self.wishes
            .switches
            .get(plugin)
            .copied()
            .unwrap_or_default()
    }

    pub fn demotions(&self) -> BTreeMap<String, Demotion> {
        self.attention.iter().filter_map(|(plugin, state)| {
            Some((plugin.clone(), state.demotion()?))
        }).collect()
    }

    pub fn demotion(&self, plugin: &str) -> Option<Demotion> {
        self.attention.get(plugin).and_then(Attention::demotion)
    }

    pub fn lane(&self, plugin: &str, asked: Lane) -> Lane {
        if self.demotion(plugin).is_some() {
            Lane::Ambient
        } else {
            asked
        }
    }

    pub fn may_light(&self, plugin: &str) -> bool {
        !self.is_quiet() && self.switches(plugin).lights && self.demotion(plugin).is_none()
    }

    pub fn remember_demotion(&mut self, plugin: &str, demotion: Demotion) {
        if self.demotion(plugin).is_none() {
            self.attention.insert(plugin.to_owned(), Attention::demoted(demotion));
        }
    }

    pub fn restore(&mut self, plugin: &str) {
        if let Some(attention) = self.attention.get_mut(plugin) {
            attention.restore();
        }
    }

    pub fn expand(
        &mut self,
        plugin: &str,
        cause: Cause,
        hold_ms: f64,
        now: f64,
    ) -> Result<f64, Refused> {
        self.interrupt(plugin, Interrupt::Expand, cause, now)?;
        Ok(hold_ms.clamp(0.0, EXPAND_MAX_MS))
    }

    pub fn flash(
        &mut self,
        plugin: &str,
        cause: Cause,
        hold_ms: f64,
        now: f64,
    ) -> Result<f64, Refused> {
        self.interrupt(plugin, Interrupt::Flash, cause, now)?;
        Ok(hold_ms.clamp(0.0, FLASH_MAX_MS))
    }

    pub fn accompany(&mut self, kind: Interrupt, now: f64) -> bool {
        let Some(banner) = self.banners.shown() else { return false };
        if self.is_quiet() || self.room() != Room::Open || !matches!(kind, Interrupt::Expand | Interrupt::Flash) {
            return false;
        }
        let (plugin, cause) = (banner.plugin.clone(), banner.cause.clone());
        let Ok(cause) = self.checked(&plugin, cause, now) else { return false };
        self.attention_of(&plugin).alongside(kind, &cause, now).is_ok()
    }

    pub fn panel_until(&mut self, seconds: u8, now: f64) -> f64 {
        let until = now + (f64::from(seconds) * 1000.0).min(EXPAND_MAX_MS);
        self.banners.panel_until(until);
        until
    }

    pub fn own_page(&mut self, plugin: &str, cause: Cause, now: f64) -> Result<(), Refused> {
        self.interrupt(plugin, Interrupt::OwnPage, cause, now)
    }

    pub fn summon(&mut self, plugin: &str, now: f64) -> Result<(), Refused> {
        self.attention_of(plugin).summon(now)
    }

    fn attention_of(&mut self, plugin: &str) -> &mut Attention {
        self.attention.entry(plugin.to_owned()).or_default()
    }

    fn checked(&self, plugin: &str, cause: Cause, now: f64) -> Result<Cause, Refused> {
        if !self.switches(plugin).interrupts {
            return Err(Refused::SwitchedOff);
        }
        let key = |source: &str| (plugin.to_owned(), source.to_owned());
        if matches!(&cause, Cause::Source(source) if self.wishes.sources_off.contains(&key(source)))
        {
            return Err(Refused::SwitchedOff);
        }
        Ok(cause.checked(|source| self.wishes.sources_on.contains(&key(source)), now))
    }

    fn interrupt(
        &mut self,
        plugin: &str,
        kind: Interrupt,
        cause: Cause,
        now: f64,
    ) -> Result<(), Refused> {
        let cause = self.checked(plugin, cause, now)?;
        if self.is_quiet() {
            return Err(Refused::Quiet);
        }
        self.attention_of(plugin).ask(kind, &cause, now)
    }

    pub fn stay(&mut self, plugin: &str, asked_ms: Option<f64>, now: f64) -> Result<f64, Refused> {
        if self.is_quiet() {
            return Err(Refused::Quiet);
        }
        let unlimited = self.switches(plugin).holds;
        self.stays.ask(plugin, asked_ms, unlimited, now)
    }

    pub fn let_go(&mut self, plugin: &str, now: f64) {
        self.stays.let_go(plugin, now);
    }

    pub fn stays_out(&self, now: f64) -> bool {
        self.stays.holds(now)
    }

    pub fn set_busy(&mut self, plugin: &str, on: bool) {
        if on {
            self.busy.insert(plugin.to_owned());
        } else {
            self.busy.remove(plugin);
        }
    }

    pub fn is_busy(&self) -> bool {
        self.busy.iter().any(|plugin| self.switches(plugin).busy)
    }

    pub fn idle_tucked(&mut self, now: f64) {
        self.stays.idle_tucked(now);
    }

    pub fn set_idle_tuck(&mut self, after_ms: Option<f64>) {
        self.stays.set_rest(after_ms);
    }

    pub fn banner(&mut self, banner: Banner, now: f64) -> (Reply, Vec<Told>) {
        let mut banner = banner.cleaned();
        let refused = |reason| (Reply::Refused(reason), Vec::new());
        let source = (banner.plugin.clone(), banner.id.clone());
        if self.wishes.sources_off.contains(&source) || banner.lane == Lane::Ambient {
            return refused(Refused::SwitchedOff);
        }
        if banner.cause == Cause::Plugin && self.wishes.sources_on.contains(&source) {
            banner.cause = Cause::Source(banner.id.clone());
        }
        banner.cause = match self.checked(&banner.plugin, banner.cause, now) {
            Ok(cause) => cause,
            Err(reason) => return refused(reason),
        };
        if (self.banners.room() == Room::Gone && !banner.travels())
            || (self.is_quiet() && banner.is_request())
        {
            let why = if banner.is_request() {
                Closed::HandedBack
            } else {
                Closed::Expired
            };
            let told = self.take(&banner.plugin, &banner.id, why, now);
            return (Reply::Nowhere, told);
        }
        let known = self.banners.position(&banner.plugin, &banner.id).is_some();
        if !known {
            let trims_one = self.banners.room() != Room::Open
                && !banner.stays()
                && self.banners.non_staying_count(&banner.plugin) >= AWAY_NON_STAYING_MAX;
            if !trims_one && self.banners.count(&banner.plugin) >= PER_PLUGIN {
                return refused(Refused::TooMany);
            }
            if !self.banners.joins_open_stack(&banner) {
                let asked =
                    self.attention_of(&banner.plugin)
                        .ask(Interrupt::Banner, &banner.cause, now);
                if let Err(reason) = asked {
                    return refused(reason);
                }
            }
        }
        let (plugin, id) = (banner.plugin.clone(), banner.id.clone());
        let told = self.banners.put(banner, &self.wishes.order, now);
        self.outlet.heard(&told);
        self.outlet.prune(&self.banners, now);
        let is_shown = self
            .banners
            .shown()
            .is_some_and(|shown| shown.is(&plugin, &id));
        let reply = match self.banners.position(&plugin, &id) {
            _ if is_shown => Reply::Shown,
            Some(ahead) => Reply::Queued { ahead },
            None => Reply::Nowhere,
        };
        (reply, told)
    }

    pub fn wishes_off(&self, plugin: &str, id: &str) -> bool {
        self.wishes.sources_off.contains(&(plugin.to_owned(), id.to_owned()))
    }

    pub fn rekey_banner(&mut self, plugin: &str, old_id: &str, new_id: &str) -> Option<Vec<Told>> {
        let old = self.banners.rekey(plugin, old_id, new_id)?;
        let told = vec![Told::Closed(old, Closed::Withdrawn)];
        self.outlet.heard(&told);
        Some(told)
    }

    pub fn withdraw(&mut self, plugin: &str, id: &str, now: f64) -> Vec<Told> {
        self.take(plugin, id, Closed::Withdrawn, now)
    }

    pub fn hold_parked(&mut self, plugin: &str, id: &str, least: f64) {
        self.banners.hold_parked(plugin, id, least);
    }

    pub fn park(&mut self, plugin: &str, id: &str, leaves_at: Option<f64>, now: f64) -> Vec<Told> {
        let told = self.banners.park(plugin, id, leaves_at, &self.wishes.order, now);
        self.outlet.heard(&told);
        told
    }

    pub fn fold_in(&mut self, plugin: &str, id: &str, now: f64) -> Vec<Told> {
        self.take(plugin, id, Closed::Expired, now)
    }

    pub fn dismiss(&mut self, plugin: &str, id: &str, now: f64) -> Vec<Told> {
        let told = self.take(plugin, id, Closed::Dismissed, now);
        if let Some(Told::Closed(banner, _)) = told.first() {
            self.attention_of(plugin).dismissed(&banner.cause, now);
        }
        told
    }

    pub fn looked_away(&mut self, now: f64) -> Vec<Told> {
        let shown = self.banners.shown().filter(|banner| !banner.stays());
        let Some(banner) = shown else {
            return Vec::new();
        };
        let (plugin, id) = (banner.plugin.clone(), banner.id.clone());
        self.take(&plugin, &id, Closed::Expired, now)
    }

    pub fn act(&mut self, plugin: &str, id: &str, now: f64) -> Vec<Told> {
        let told = self.take(plugin, id, Closed::Acted, now);
        if !told.is_empty() {
            self.attention_of(plugin).acted(now);
        }
        told
    }

    fn take(&mut self, plugin: &str, id: &str, why: Closed, now: f64) -> Vec<Told> {
        let told = self.banners.take(plugin, id, why, &self.wishes.order, now);
        self.outlet.heard(&told);
        told
    }

    pub fn pulled_out(&mut self, plugin: &str, cause: Cause, now: f64) {
        self.pulled = Some(Pulled {
            plugin: plugin.to_owned(),
            cause,
            at: now,
        });
    }

    pub fn stop_pulling(&mut self) {
        self.pulled = None;
    }

    pub fn folded(&mut self, now: f64) -> Option<String> {
        let pulled = self
            .pulled
            .take()
            .filter(|pulled| now - pulled.at <= PULLED_MS)?;
        self.attention_of(&pulled.plugin)
            .dismissed(&pulled.cause, now);
        Some(pulled.plugin)
    }

    pub fn pressed_inside(&mut self, plugin: &str, now: f64) -> bool {
        let used = self
            .pulled
            .take_if(|pulled| pulled.plugin == plugin)
            .is_some();
        if used {
            self.attention_of(plugin).acted(now);
        }
        used
    }

    pub fn plugin_stopped(&mut self, plugin: &str, now: f64) -> Vec<Told> {
        self.pulled.take_if(|pulled| pulled.plugin == plugin);
        self.stays.let_go(plugin, now);
        self.busy.remove(plugin);
        let told = self.banners.clear(plugin, &self.wishes.order, now);
        self.outlet.heard(&told);
        told
    }

    pub fn hover_banner(&mut self, inside: bool, now: f64) {
        self.banners.hover(inside, now);
    }

    pub fn set_quiet(&mut self, quiet: bool, now: f64) -> Vec<Told> {
        let outlet = &self.outlet;
        let told = self.banners.set_quiet(
            quiet,
            |banner| outlet.was_seen(banner),
            &self.wishes.order,
            now,
        );
        self.outlet.heard(&told);
        self.outlet.prune(&self.banners, now);
        told
    }

    pub fn errands(&mut self, now: f64) -> Vec<Errand> {
        self.outlet.errands(&self.banners, now)
    }

    pub fn asked_for(&mut self, plugin: &str, id: &str, now: f64) -> Vec<Told> {
        let told = self.banners.ask_for(plugin, id, &self.wishes.order, now);
        self.outlet.heard(&told);
        if self.is_quiet() {
            self.outlet.used_up(plugin, id);
        }
        told
    }

    pub fn more_used_up(&mut self) {
        if self.is_quiet() {
            self.outlet.more_used_up();
        }
    }

    pub fn toast_shown(&mut self, plugin: &str, id: &str) {
        self.outlet.shown(plugin, id);
    }

    pub fn toast_never_shown(&mut self, plugin: &str, id: &str) {
        self.outlet.never_shown(plugin, id);
    }

    pub fn toast_unseen(&self, plugin: &str, id: &str) -> bool {
        let banner = self.banners.banner(plugin, id);
        banner.is_some_and(|banner| banner.travels() && !self.outlet.was_seen(banner))
    }

    pub fn toast_refused(&mut self, plugin: &str, id: &str) {
        self.outlet.refused(plugin, id);
    }

    pub fn due_at(&self) -> Option<f64> {
        [
            self.banners.due_at(),
            self.stays.due_at(),
            self.outlet.due_at(&self.banners),
        ]
        .into_iter()
        .flatten()
        .min_by(f64::total_cmp)
    }

    pub fn tick(&mut self, now: f64) -> Vec<Told> {
        self.stays.tick(now);
        let told = self.banners.tick(&self.wishes.order, now);
        self.outlet.heard(&told);
        self.outlet.prune(&self.banners, now);
        told
    }
}

fn is_forbidden(
    wishes: &Wishes,
    attention: &BTreeMap<String, Attention>,
    plugin: &str,
    id: &str,
    cause: &Cause,
) -> bool {
    !wishes.switches.get(plugin).copied().unwrap_or_default().interrupts
        || wishes.sources_off.contains(&(plugin.to_owned(), id.to_owned()))
        || matches!(cause, Cause::Source(source) if wishes.sources_off.contains(&(plugin.to_owned(), source.clone())))
        || (!cause.must_reach_user() && attention.get(plugin).and_then(Attention::demotion).is_some())
}

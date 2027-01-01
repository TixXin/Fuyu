use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use fuyu_system_base::timer::{
    Acted, After, At, Due, Every, MAX_ACTIONS, MAX_ID, MAX_TIMERS, MIN_EVERY_MS, Notice, event,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    Inner,
    presentation::{Attempt, Presentation},
};
use crate::{Error, Result};

const CLOCK_SLACK_MS: i64 = 2_000;
const MAX_WAITING: usize = 100;
const LONGEST_MS: u64 = 10 * 366 * 86_400_000;
const COALESCE_FROM_MS: u64 = 10_000;

type Key = (String, String);

#[derive(Debug, Clone, Copy)]
pub struct Instant {
    pub wall: i64,
    pub steady: i64,
    pub offset: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Kind {
    At { at_ms: i64 },
    After { since_ms: i64, millis: u64 },
}

#[derive(Debug, Clone)]
struct Slip {
    kind: Kind,
    notice: Option<Notice>,
    anchor: i64,
}

#[derive(Debug, Clone)]
struct Repeat {
    millis: u64,
    next: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SavedSlip {
    owner: String,
    id: String,
    #[serde(flatten)]
    kind: Kind,
    #[serde(default)]
    notice: Option<Notice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SavedRinging {
    owner: String,
    id: String,
    notice: Notice,
    #[serde(default)]
    due: Option<Due>,
    #[serde(default)]
    shown: bool,
    #[serde(default)]
    announced: bool,
    #[serde(skip)]
    attempt: Attempt,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Waiting {
    #[serde(skip)]
    pub sending: std::sync::Weak<()>,
    pub owner: String,
    pub id: String,
    pub event: String,
    pub body: Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    version: u32,
    seq: u64,
    timers: Vec<SavedSlip>,
    ringing: Vec<SavedRinging>,
    waiting: Vec<Waiting>,
}

#[derive(Default)]
pub struct Step {
    pub repeats: Vec<(String, Due)>,
    pub expired: Vec<Key>,
    pub clock_changed: Vec<String>,
    pub save: bool,
    pub wait_ms: Option<i64>,
}

#[derive(Clone, Default)]
pub struct Core {
    slips: BTreeMap<Key, Slip>,
    repeats: BTreeMap<Key, Repeat>,
    ringing: BTreeMap<Key, SavedRinging>,
    pub waiting: Vec<Waiting>,
    seq: u64,
    seen: Option<(i64, i64, i32)>,
}

impl Core {
    pub fn load(saved: Saved, now: Instant) -> Self {
        let mut core = Self {
            seq: saved.seq,
            waiting: saved.waiting,
            ..Self::default()
        };
        core.merge_slips(saved.timers, now);
        let mut seen = BTreeSet::new();
        core.waiting.retain(|item| {
            if item.event == event::DUE && let Some(seq) = item.body["seq"].as_u64() {
                core.seq = core.seq.max(seq);
                return seen.insert((item.owner.clone(), seq));
            }
            true
        });
        for mut ringing in saved.ringing {
            silence_invalid_volume(&mut ringing.notice);
            if ringing.due.is_none() {
                ringing.due = core.waiting.iter().rev().find(|item| {
                    item.owner == ringing.owner && item.id == ringing.id && item.event == event::DUE
                }).and_then(|item| serde_json::from_value(item.body.clone()).ok());
            }
            if let Some(due) = &ringing.due {
                core.seq = core.seq.max(due.seq);
            }
            core.ringing.insert((ringing.owner.clone(), ringing.id.clone()), ringing);
        }
        core
    }

    pub fn absorb(&mut self, saved: Saved, now: Instant) {
        let older = Self::load(saved, now);
        self.seq = self.seq.max(older.seq);
        for (key, slip) in older.slips {
            self.slips.entry(key).or_insert(slip);
        }
        for (key, notice) in older.ringing {
            self.ringing.entry(key).or_insert(notice);
        }
        let mut waiting = older.waiting;
        waiting.append(&mut self.waiting);
        self.waiting = waiting;
    }

    fn merge_slips(&mut self, timers: Vec<SavedSlip>, now: Instant) {
        for mut saved in timers {
            if let Some(notice) = &mut saved.notice {
                silence_invalid_volume(notice);
            }
            let anchor = match &mut saved.kind {
                Kind::At { .. } => 0,
                Kind::After { since_ms, .. } => {
                    *since_ms = (*since_ms).min(now.wall);
                    now.steady - (now.wall - *since_ms)
                }
            };
            let slip = Slip {
                kind: saved.kind,
                notice: saved.notice,
                anchor,
            };
            self.slips.insert((saved.owner, saved.id), slip);
        }
    }

    pub fn save(&self) -> Saved {
        Saved {
            version: 1,
            seq: self.seq,
            timers: self
                .slips
                .iter()
                .map(|((owner, id), slip)| SavedSlip {
                    owner: owner.clone(),
                    id: id.clone(),
                    kind: slip.kind.clone(),
                    notice: slip.notice.clone(),
                })
                .collect(),
            ringing: self.ringing.values().cloned().collect(),
            waiting: self.waiting.clone(),
        }
    }

    pub fn is_idle(&self) -> bool {
        self.slips.is_empty() && self.repeats.is_empty() && !self.pending()
    }

    pub fn pending(&self) -> bool {
        self.ringing.values().any(|ring| !ring.shown && ring.due.is_some())
    }

    pub(super) fn presentations(&self, timer: &Arc<Inner>) -> Vec<(String, Due, Notice, Presentation)> {
        let mut offers = Vec::new();
        for ring in self.ringing.values() {
            if !ring.shown && let Some(due) = &ring.due
                && let Some(ticket) = ring.attempt.offer(due.seq, !ring.announced, timer)
            {
                offers.push((ring.owner.clone(), due.clone(), ring.notice.clone(), ticket));
            }
        }
        offers.sort_by_key(|(_, due, _, _)| due.seq);
        offers
    }

    pub fn confirm(&mut self) -> bool {
        let mut changed = false;
        for ring in self.ringing.values_mut() {
            if !ring.announced && ring.attempt.started() {
                ring.announced = true;
                changed = true;
            }
            if !ring.shown && ring.attempt.shown() {
                ring.shown = true;
                changed = true;
            }
        }
        changed
    }

    pub fn at(&mut self, owner: &str, at: At) -> Result<bool> {
        check_notice(at.notice.as_ref())?;
        let key = self.make_room(owner, &at.id)?;
        let replaced = self.replace(&key, true);
        let slip = Slip {
            kind: Kind::At { at_ms: at.at_ms },
            notice: at.notice,
            anchor: 0,
        };
        self.slips.insert(key, slip);
        Ok(replaced)
    }

    pub fn after(&mut self, owner: &str, after: After, now: Instant) -> Result<bool> {
        check_notice(after.notice.as_ref())?;
        check_length(after.millis)?;
        let key = self.make_room(owner, &after.id)?;
        let replaced = self.replace(&key, true);
        let kind = Kind::After {
            since_ms: now.wall,
            millis: after.millis,
        };
        self.slips.insert(
            key,
            Slip {
                kind,
                notice: after.notice,
                anchor: now.steady,
            },
        );
        Ok(replaced)
    }

    pub fn ensure(&mut self, owner: &str, after: After, now: Instant) -> Result<bool> {
        check_id(&after.id)?;
        let key = (owner.to_owned(), after.id.clone());
        let there = self.slips.contains_key(&key)
            || self.repeats.contains_key(&key)
            || self.ringing.contains_key(&key)
            || self.unheard(&key);
        if there {
            return Ok(false);
        }
        self.after(owner, after, now)?;
        Ok(true)
    }

    pub fn every(&mut self, owner: &str, every: Every, now: Instant) -> Result<bool> {
        if every.millis < MIN_EVERY_MS {
            return Err(Error::invalid(format!(
                "the shortest interval is {MIN_EVERY_MS} ms"
            )));
        }
        check_length(every.millis)?;
        let key = self.make_room(owner, &every.id)?;
        let replaced = self.replace(&key, false);
        let next = coalesce(now.steady + signed(every.millis), every.millis);
        self.repeats.insert(
            key,
            Repeat {
                millis: every.millis,
                next,
            },
        );
        Ok(replaced)
    }

    pub fn persistent(&self, owner: &str, id: &str) -> bool {
        let key = (owner.to_owned(), id.to_owned());
        self.slips.contains_key(&key) || self.ringing.contains_key(&key)
    }

    pub fn cancel(&mut self, owner: &str, id: &str) -> Result<bool> {
        check_id(id)?;
        Ok(self.forget(&(owner.to_owned(), id.to_owned())))
    }

    pub fn holds(&self, owner: &str) -> bool {
        self.slips.keys().chain(self.repeats.keys()).chain(self.ringing.keys())
            .any(|key| key.0 == owner)
            || self.waiting.iter().any(|item| item.owner == owner)
    }

    pub fn release(&mut self, owner: &str) -> Vec<String> {
        let ringing: Vec<String> = self
            .ringing
            .keys()
            .filter(|key| key.0 == owner)
            .map(|key| key.1.clone())
            .collect();
        self.slips.retain(|key, _| key.0 != owner);
        self.repeats.retain(|key, _| key.0 != owner);
        self.ringing.retain(|key, _| key.0 != owner);
        self.waiting.retain(|waiting| waiting.owner != owner);
        ringing
    }

    pub fn snooze(&mut self, owner: &str, id: &str, millis: u64, now: Instant) -> Result<()> {
        check_length(millis)?;
        let key = (owner.to_owned(), id.to_owned());
        let notice = self
            .ringing
            .get(&key)
            .map(|ring| ring.notice.clone())
            .ok_or_else(|| not_ringing(id))?;
        if !notice.snooze {
            return Err(Error::invalid("this notice does not offer to ring again"));
        }
        self.ringing.remove(&key);
        if !self.slips.contains_key(&key) && !self.repeats.contains_key(&key) {
            let kind = Kind::After {
                since_ms: now.wall,
                millis,
            };
            self.slips.insert(
                key,
                Slip {
                    kind,
                    notice: Some(notice),
                    anchor: now.steady,
                },
            );
        }
        self.tell_acted(owner, id, "snooze");
        Ok(())
    }

    pub fn acted(&mut self, owner: &str, id: &str, action: &str) -> Result<()> {
        let key = (owner.to_owned(), id.to_owned());
        let notice = &self.ringing.get(&key).ok_or_else(|| not_ringing(id))?.notice;
        if action != "dismiss" && !notice.actions.iter().any(|known| known.id == action) {
            return Err(Error::invalid(format!(
                "the notice of {id} has no button {action}"
            )));
        }
        self.ringing.remove(&key);
        self.tell_acted(owner, id, action);
        Ok(())
    }

    pub fn step(&mut self, now: Instant) -> Step {
        let mut step = Step {
            save: self.confirm(),
            ..Step::default()
        };
        self.ringing.retain(|key, ring| {
            let (Some(due), Some(limit)) = (&ring.due, ring.notice.expires_after_ms) else {
                return true;
            };
            if ring.shown || now.wall.saturating_sub(due.due_ms) <= signed(limit) {
                return true;
            }
            if let Some(waiting) = self.waiting.iter_mut().find(|item| {
                item.owner == key.0 && item.event == event::DUE && item.body["seq"] == due.seq
            }) {
                waiting.body["missed"] = Value::Bool(true);
            }
            if ring.attempt.started() {
                step.expired.push(key.clone());
            }
            step.save = true;
            false
        });
        if self.jumped(now) {
            let owners: BTreeSet<&String> = self
                .slips
                .keys()
                .chain(self.repeats.keys())
                .map(|key| &key.0)
                .collect();
            step.clock_changed = owners.into_iter().cloned().collect();
        }
        self.ring_slips(now, &mut step);
        self.ring_repeats(now, &mut step);
        step
    }

    fn jumped(&mut self, now: Instant) -> bool {
        let before = self.seen.replace((now.wall, now.steady, now.offset));
        before.is_some_and(|(wall, steady, offset)| {
            offset != now.offset
                || ((now.wall - wall) - (now.steady - steady)).abs() > CLOCK_SLACK_MS
        })
    }

    fn ring_slips(&mut self, now: Instant, step: &mut Step) {
        let mut due_keys = Vec::new();
        for (key, slip) in &mut self.slips {
            let due = match &mut slip.kind {
                Kind::At { at_ms } => *at_ms,
                Kind::After { since_ms, millis } => {
                    let steady_since = now.wall - (now.steady - slip.anchor);
                    if *since_ms - steady_since > CLOCK_SLACK_MS {
                        *since_ms = steady_since;
                        step.save = true;
                    }
                    (*since_ms)
                        .min(steady_since)
                        .saturating_add(signed(*millis))
                }
            };
            if now.wall >= due {
                due_keys.push((due, key.clone()));
            } else {
                sooner(&mut step.wait_ms, due.saturating_sub(now.wall));
            }
        }
        due_keys.sort();
        for (due_ms, key) in due_keys {
            let Some(slip) = self.slips.remove(&key) else {
                continue;
            };
            self.seq += 1;
            let late = now.wall.saturating_sub(due_ms);
            let missed = slip
                .notice
                .as_ref()
                .and_then(|notice| notice.expires_after_ms)
                .is_some_and(|limit| late > signed(limit));
            let due = Due::new(key.1.clone(), self.seq, due_ms, now.wall).with_missed(missed);
            let notice = slip.notice.filter(|_| !missed);
            if let Some(notice) = notice {
                self.ringing.insert(key.clone(), SavedRinging {
                    owner: key.0.clone(),
                    id: key.1.clone(),
                    notice,
                    due: Some(due.clone()),
                    shown: false,
                    announced: false,
                    attempt: Attempt::default(),
                });
            }
            self.wait_to_tell(&key.0, &key.1, event::DUE, &due);
            step.save = true;
        }
    }

    fn ring_repeats(&mut self, now: Instant, step: &mut Step) {
        for (key, repeat) in &mut self.repeats {
            if now.steady >= repeat.next {
                self.seq += 1;
                let due = Due::new(key.1.clone(), self.seq, now.wall - (now.steady - repeat.next), now.wall).with_missed(false);
                step.repeats.push((key.0.clone(), due));
                let interval = signed(repeat.millis);
                let mut next = repeat.next + interval;
                if next <= now.steady {
                    next = now.steady + interval;
                }
                repeat.next = coalesce(next, repeat.millis);
            }
            sooner(&mut step.wait_ms, repeat.next - now.steady);
        }
    }

    fn make_room(&self, owner: &str, id: &str) -> Result<Key> {
        check_id(id)?;
        let key = (owner.to_owned(), id.to_owned());
        if self.slips.contains_key(&key) || self.repeats.contains_key(&key) {
            return Ok(key);
        }
        let held = self
            .slips
            .keys()
            .chain(self.repeats.keys())
            .filter(|held| held.0 == owner)
            .count();
        if held >= MAX_TIMERS {
            return Err(Error::busy(format!(
                "a plugin can hold {MAX_TIMERS} timers"
            )));
        }
        Ok(key)
    }

    fn replace(&mut self, key: &Key, keep_unheard: bool) -> bool {
        let slip = self.slips.remove(key).is_some();
        let repeat = self.repeats.remove(key).is_some();
        if keep_unheard && self.unheard(key) {
            return false;
        }
        let ringing = self.ringing.remove(key).is_some();
        slip || repeat || ringing
    }

    fn unheard(&self, key: &Key) -> bool {
        self.waiting.iter().any(|waiting| {
            waiting.owner == key.0 && waiting.id == key.1 && waiting.event == event::DUE
        })
    }

    fn forget(&mut self, key: &Key) -> bool {
        let slip = self.slips.remove(key).is_some();
        let repeat = self.repeats.remove(key).is_some();
        let ringing = self.ringing.remove(key).is_some();
        let before = self.waiting.len();
        self.waiting
            .retain(|waiting| waiting.owner != key.0 || waiting.id != key.1);
        slip || repeat || ringing || before != self.waiting.len()
    }

    fn tell_acted(&mut self, owner: &str, id: &str, action: &str) {
        let acted = Acted::new(id.to_owned(), action.to_owned());
        self.wait_to_tell(owner, id, event::ACTED, &acted);
    }

    fn wait_to_tell(&mut self, owner: &str, id: &str, event: &str, body: &impl Serialize) {
        let Ok(body) = serde_json::to_value(body) else {
            return;
        };
        let waiting = Waiting {
            sending: std::sync::Weak::new(),
            owner: owner.to_owned(),
            id: id.to_owned(),
            event: event.to_owned(),
            body,
        };
        self.waiting.push(waiting);
        let in_stream = self
            .waiting
            .iter()
            .filter(|waiting| waiting.owner == owner && waiting.event == event)
            .count();
        if in_stream > MAX_WAITING
            && let Some(oldest) = self
                .waiting
                .iter()
                .position(|waiting| waiting.owner == owner && waiting.event == event)
        {
            self.waiting.remove(oldest);
        }
    }
}

fn check_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > MAX_ID {
        return Err(Error::invalid(format!("a timer id is 1 to {MAX_ID} bytes")));
    }
    Ok(())
}

fn check_length(millis: u64) -> Result<()> {
    if millis > LONGEST_MS {
        return Err(Error::invalid("a timer cannot be longer than ten years"));
    }
    Ok(())
}

fn check_notice(notice: Option<&Notice>) -> Result<()> {
    let Some(notice) = notice else { return Ok(()) };
    if !notice.valid_volume() {
        return Err(Error::invalid("the timer volume must be between 0 and 1"));
    }
    let fits = |text: &str, most: usize| text.chars().count() <= most;
    let actions = notice.actions.len() <= MAX_ACTIONS
        && notice
            .actions
            .iter()
            .all(|action| !action.id.is_empty() && fits(&action.id, 64) && fits(&action.label, 60));
    let texts = fits(&notice.title, 200) && fits(&notice.body, 2_000);
    let sound = notice.sound.as_deref().is_none_or(|sound| fits(sound, 128));
    if notice.title.is_empty() || !texts || !actions || !sound {
        return Err(Error::invalid("the notice is empty or too long"));
    }
    Ok(())
}

fn silence_invalid_volume(notice: &mut Notice) {
    if !notice.valid_volume() {
        notice.volume = Some(0.0);
    }
}

fn not_ringing(id: &str) -> Error {
    Error::not_found(format!("{id} is not ringing"))
}

fn signed(millis: u64) -> i64 {
    i64::try_from(millis).unwrap_or(i64::MAX)
}

fn coalesce(next: i64, millis: u64) -> i64 {
    if millis < COALESCE_FROM_MS {
        return next;
    }
    next.saturating_add(999) / 1_000 * 1_000
}

fn sooner(wait: &mut Option<i64>, candidate: i64) {
    let candidate = candidate.max(0);
    *wait = Some(wait.map_or(candidate, |known| known.min(candidate)));
}

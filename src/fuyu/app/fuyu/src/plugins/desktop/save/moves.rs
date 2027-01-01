mod commit;

use std::{collections::BTreeMap, sync::{Arc, Weak}};

use app_kernel::{Kernel, PluginState, PluginStates};
use app_shell_core::desktop::{MOST, cards::Card, frame::Frame, ground::Home, settings::Saved};
use app_shell_settings::Source;

use super::{configuration::{Instances, installed, same_card, same_config, unique}, drag::Origin};

#[derive(PartialEq)]
struct Geometry(Home, Frame);

impl Geometry {
    fn of(card: &Card) -> Self {
        Self(card.home.clone(), card.frame)
    }

    fn matches(&self, card: &Card) -> bool {
        self.0 == card.home && self.1 == card.frame
    }

    fn put(&self, card: &mut Card) {
        card.home.clone_from(&self.0);
        card.frame = self.1;
    }
}

enum Owner {
    Drag(Origin),
    Rejected,
    Observed(PluginState, Weak<Kernel>, Weak<()>),
}

struct Move {
    before: Geometry,
    after: Geometry,
    owner: Owner,
}

impl Move {
    fn dragged(&self) -> bool {
        !matches!(self.owner, Owner::Observed(..))
    }

    fn still_owned(&self, kernel: &Kernel, states: &PluginStates, card: &Card) -> bool {
        match &self.owner {
            Owner::Drag(origin) => origin.permits(kernel, states, card),
            Owner::Rejected => false,
            Owner::Observed(owner, original, instance) => installed(states, card).is_some_and(|now| {
                std::ptr::eq(original.as_ptr(), kernel) && instance.strong_count() != 0
                    && owner.same_package(now) == Some(true)
                    && owner.runtime == now.runtime && owner.since == now.since
            }),
        }
    }
}

#[derive(Default)]
pub(super) struct Moves(BTreeMap<String, Move>);

pub(super) fn continuing(before: &Card, now: &Card) -> bool {
    same_card(before, now) && (now.revision > before.revision || same_config(before, now))
}

impl Moves {
    pub(super) fn land(
        &mut self,
        id: &str,
        from: (Home, Frame),
        to: (Home, Frame),
        origin: Origin,
        awaiting_layout: bool,
    ) {
        let mut before = Geometry(from.0, from.1);
        let after = Geometry(to.0, to.1);
        if let Some(prior) = self.0.remove(id) && prior.after == before {
            before = prior.before;
        }
        if before != after || awaiting_layout {
            self.0.insert(id.to_owned(), Move { before, after, owner: Owner::Drag(origin) });
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn changed(base: &Saved, visible: &Saved) -> bool {
        visible.cards.items.iter().any(|card| {
            base.cards.get(&card.id).is_some_and(|old| old.home != card.home || old.frame != card.frame)
        })
    }

    pub(super) fn observe(
        &mut self,
        confirmed: &Saved,
        previous: &Saved,
        visible: &Saved,
        source: &dyn Source,
        owners: Option<(&Arc<Kernel>, &Instances)>,
        track_recovery: bool,
    ) {
        let track = track_recovery && !confirmed.settings.locked && !previous.settings.locked
            && !visible.settings.locked && visible.cards.items.len() <= MOST;
        let mut snapshot = None;
        self.0.retain(|id, movement| {
            if movement.dragged() {
                if !unique(visible, id).is_some_and(|card| movement.after.matches(card)) {
                    return false;
                }
                let (raw, trouble) = snapshot.get_or_insert_with(|| source.desktop_before_cleanup());
                if trouble.is_some() || raw.settings.locked
                    || !unique(confirmed, id).zip(unique(raw, id)).is_some_and(|(base, now)| continuing(base, now))
                {
                    movement.owner = Owner::Rejected;
                }
                return true;
            }
            track && unique(previous, id).is_some_and(|before| movement.after.matches(before)
                && unique(visible, id).is_some_and(|after| same_card(before, after)))
        });
        if !track {
            return;
        }
        let mut states = None;
        for after in &visible.cards.items {
            let id = &after.id;
            let Some(before) = unique(previous, id) else { continue };
            if self.0.get(id).is_some_and(Move::dragged)
                || (before.frame == after.frame && before.home == after.home)
            {
                continue;
            }
            let prior = self.0.remove(id);
            let Some(base) = unique(confirmed, id) else { continue };
            if unique(visible, id).is_none() || !same_card(base, before) || !same_card(before, after)
                || !base.frame.is_good() || !before.frame.is_good() || !after.frame.is_good()
            {
                continue;
            }
            let Some((kernel, instances)) = owners else { continue };
            let Some(instance) = instances.bind(id) else { continue };
            let current = states.get_or_insert_with(|| kernel.plugin_states());
            let (raw, trouble) = snapshot.get_or_insert_with(|| source.desktop_before_cleanup());
            let Some(owner) = installed(current, base) else { continue };
            if trouble.is_none() && (raw.settings.locked
                || !unique(raw, id).is_some_and(|card| continuing(base, card)))
            {
                continue;
            }
            let start = match prior {
                Some(prior) if prior.still_owned(kernel, current, base) => prior.before,
                None if trouble.is_none() => Geometry::of(before),
                _ => continue,
            };
            if !start.matches(after) {
                let owner = Owner::Observed(owner.clone(), Arc::downgrade(kernel), instance);
                self.0.insert(id.clone(), Move { before: start, after: Geometry::of(after), owner });
            }
        }
    }

    pub(super) fn retain_pending(&mut self, base: &Saved, visible: &Saved, write_failed: bool) {
        self.0.retain(|id, movement| {
            let Some(before) = unique(base, id) else { return false };
            let Some(after) = unique(visible, id) else { return false };
            if !movement.after.matches(after) || movement.after.matches(before) {
                return false;
            }
            if write_failed {
                movement.before = Geometry::of(before);
            }
            movement.dragged() || (!base.settings.locked && !visible.settings.locked
                && same_card(before, after) && movement.before.matches(before))
        });
    }

    pub(super) fn preview(&mut self, show: &mut Saved, visible: &Saved, kernel: Option<&Kernel>) {
        if self.is_empty() {
            return;
        }
        let states = kernel.map(Kernel::plugin_states).unwrap_or_default();
        self.0.retain(|id, movement| {
            let Some(after) = unique(visible, id) else { return false };
            let Some(card) = show.cards.items.iter_mut().find(|card| card.id == *id) else { return false };
            if visible.settings.locked || !same_card(card, after)
                || !movement.after.matches(after)
                || !kernel.is_some_and(|kernel| movement.still_owned(kernel, &states, card))
            {
                return false;
            }
            movement.after.put(card);
            true
        });
    }

    pub(super) fn proposal(
        &mut self,
        base: &mut Saved,
        visible: &Saved,
        latest: &Saved,
        raw: &Saved,
        kernel: Option<&Kernel>,
    ) -> Saved {
        let mut proposal = base.clone();
        proposal.settings = visible.settings;
        if self.is_empty() {
            return proposal;
        }
        let states = kernel.map(Kernel::plugin_states).unwrap_or_default();
        self.0.retain(|id, movement| {
            let Some(before) = base.cards.items.iter_mut().find(|card| card.id == *id) else { return false };
            let Some(after) = proposal.cards.items.iter_mut().find(|card| card.id == *id) else { return false };
            if latest.settings.locked || visible.settings.locked || raw.settings.locked
                || latest.cards.made < base.cards.made
                || !kernel.is_some_and(|kernel| movement.still_owned(kernel, &states, before))
                || !unique(visible, id).is_some_and(|card| same_card(before, card) && movement.after.matches(card))
                || !unique(raw, id).is_some_and(|card| continuing(before, card))
                || !unique(latest, id).is_some_and(|card| continuing(before, card))
            {
                return false;
            }
            movement.before.put(before);
            movement.after.put(after);
            true
        });
        proposal
    }
}

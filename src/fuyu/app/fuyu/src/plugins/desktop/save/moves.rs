use std::collections::BTreeMap;

use app_kernel::{Kernel, PluginState, PluginStates};
use app_shell_core::desktop::{MOST, cards::Card, frame::Frame, ground::Home, settings::Saved};
use app_shell_settings::{DesktopSave, Source};

use super::configuration::{installed, same_card, same_config, unique};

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

struct Move {
    before: Geometry,
    after: Geometry,
    owner: PluginState,
}

impl Move {
    fn still_owned(&self, states: &PluginStates, card: &Card) -> bool {
        installed(states, card).is_some_and(|now| {
            self.owner.same_package(now) == Some(true)
                && self.owner.runtime == now.runtime && self.owner.since == now.since
        })
    }
}

#[derive(Default)]
pub(super) struct Moves(BTreeMap<String, Move>);

fn continuing(before: &Card, now: &Card) -> bool {
    same_card(before, now) && (now.revision > before.revision || same_config(before, now))
}

impl Moves {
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
        kernel: Option<&Kernel>,
    ) {
        if confirmed.settings.locked || previous.settings.locked || visible.settings.locked
            || visible.cards.items.len() > MOST
        {
            self.0.clear();
            return;
        }
        self.0.retain(|id, movement| {
            unique(previous, id).is_some_and(|before| movement.after.matches(before)
                && unique(visible, id).is_some_and(|after| same_card(before, after)))
        });
        let mut evidence = None;
        for after in &visible.cards.items {
            let id = &after.id;
            let Some(before) = unique(previous, id) else { continue };
            if before.frame == after.frame && before.home == after.home {
                continue;
            }
            let prior = self.0.remove(id);
            let Some(base) = unique(confirmed, id) else { continue };
            if unique(visible, id).is_none() || !same_card(base, before) || !same_card(before, after)
                || !base.frame.is_good() || !before.frame.is_good() || !after.frame.is_good()
            {
                continue;
            }
            let Some(kernel) = kernel else { continue };
            let (states, (raw, trouble)) = evidence.get_or_insert_with(|| {
                (kernel.plugin_states(), source.desktop_before_cleanup())
            });
            let Some(owner) = installed(states, base) else { continue };
            if trouble.is_none() && (raw.settings.locked
                || !unique(raw, id).is_some_and(|card| continuing(base, card)))
            {
                continue;
            }
            let start = match prior {
                Some(prior) if prior.still_owned(states, base) => prior.before,
                None if trouble.is_none() => Geometry::of(before),
                _ => continue,
            };
            if !start.matches(after) {
                self.0.insert(id.clone(), Move { before: start, after: Geometry::of(after), owner: owner.clone() });
            }
        }
    }

    pub(super) fn retain_pending(&mut self, base: &Saved, visible: &Saved, write_failed: bool) {
        self.0.retain(|id, movement| {
            let Some(before) = unique(base, id) else { return false };
            let Some(after) = unique(visible, id) else { return false };
            if base.settings.locked || visible.settings.locked || !same_card(before, after)
                || !movement.after.matches(after) || movement.after.matches(before)
            {
                return false;
            }
            if write_failed {
                movement.before = Geometry::of(before);
            }
            movement.before.matches(before)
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
                || !movement.after.matches(after) || !movement.still_owned(&states, card)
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
                || latest.cards.made < base.cards.made || !movement.still_owned(&states, before)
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

    pub(super) fn commit(
        &self,
        store: &dyn Source,
        kernel: Option<&Kernel>,
        original: &Saved,
        layout: &Saved,
    ) -> Result<DesktopSave, String> {
        if self.is_empty() {
            return store.set_desktop_from(original, layout);
        }
        let Some(kernel) = kernel else { return Ok(DesktopSave::Conflict) };
        let plugins = self.0.keys().filter_map(|id| unique(original, id).map(|card| card.plugin.as_str())).collect();
        kernel.try_with_installed_providers(plugins, || {
            let states = kernel.plugin_states();
            let (raw, trouble) = store.desktop_before_cleanup();
            if let Some(error) = trouble {
                return Err(error);
            }
            if raw.settings.locked {
                return Ok(DesktopSave::Conflict);
            }
            let mut checked = original.clone();
            for card in &mut checked.cards.items {
                let Some(movement) = self.0.get(&card.id) else { continue };
                let Some(now) = unique(&raw, &card.id) else { continue };
                if movement.still_owned(&states, card) && continuing(card, now)
                    && now.home == card.home && now.frame.is_good() && now.frame.sized() == card.frame
                    && movement.before.matches(card)
                    && unique(layout, &card.id).is_some_and(|next| movement.after.matches(next))
                {
                    movement.after.put(card);
                }
            }
            if checked == *original {
                return Ok(DesktopSave::Conflict);
            }
            store.set_desktop_from(original, &checked)
        }).unwrap_or(Ok(DesktopSave::Conflict))
    }
}

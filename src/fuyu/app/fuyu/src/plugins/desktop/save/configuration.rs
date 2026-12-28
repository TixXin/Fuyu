use std::{collections::{BTreeSet, VecDeque}, sync::Arc};

use app_kernel::{Kernel, PluginRecord, PluginState, PluginStates, Status};
use app_shell_core::desktop::{MOST, cards::Card, settings::Saved};
use app_shell_settings::{DesktopSave, Source};

const MAX_PER_CARD: usize = 8;
const MAX_PENDING: usize = MOST * 2;

pub(super) fn unique<'a>(saved: &'a Saved, id: &str) -> Option<&'a Card> {
    let mut matching = saved.cards.items.iter().filter(|card| card.id == id);
    let card = matching.next()?;
    (matching.next().is_none() && !id.trim().is_empty()).then_some(card)
}

pub(super) fn same_card(a: &Card, b: &Card) -> bool {
    a.id == b.id && a.plugin == b.plugin && a.widget == b.widget
}

pub(super) fn same_config(a: &Card, b: &Card) -> bool {
    a.revision == b.revision && a.settings == b.settings
}

pub(super) fn installed<'a>(states: &'a PluginStates, card: &Card) -> Option<&'a PluginState> {
    let PluginRecord::Installed(owner) = states.get(&card.plugin)? else { return None };
    (owner.declares_widget(&card.widget) == Some(true) && owner.version.is_some()
        && owner.saved_on() && !owner.paused && !owner.runtime_blocked && !owner.update_pending
        && matches!(owner.status, Some(Status::Running | Status::Idle))).then_some(owner)
}

fn has_revision(saved: &Saved, expected: &Card) -> bool {
    unique(saved, &expected.id).is_some_and(|card| same_card(card, expected) && same_config(card, expected))
}

pub(super) fn layout_only(original: &Saved, visible: &Saved) -> Saved {
    let mut layout = visible.clone();
    for card in &mut layout.cards.items {
        if let Some(before) = original.cards.get(&card.id) {
            card.settings.clone_from(&before.settings);
            card.revision = before.revision;
        } else {
            card.settings.clear();
            card.revision = 0;
        }
    }
    layout
}

pub(super) struct Configuration {
    before: Card,
    after: Card,
    expected: PluginStates,
}

impl Configuration {
    fn apply(&self, saved: &mut Saved) -> bool {
        if !has_revision(saved, &self.before) {
            return false;
        }
        let Some(card) = saved.cards.items.iter_mut().find(|card| card.id == self.before.id) else {
            return false;
        };
        card.settings.clone_from(&self.after.settings);
        card.revision = self.after.revision;
        true
    }

    pub(super) fn commit(&self, source: &dyn Source, original: &Saved) -> Result<DesktopSave, String> {
        let mut proposed = original.clone();
        if !self.apply(&mut proposed) {
            return Ok(DesktopSave::Conflict);
        }
        source.set_desktop_card_from(original, &proposed, &self.before.id, &self.expected)
    }
}

#[derive(Default)]
pub(super) struct Queue(VecDeque<Arc<Configuration>>);

impl Queue {
    pub(super) fn observe(
        &mut self,
        confirmed: &Saved,
        previous: &Saved,
        visible: &Saved,
        source: &dyn Source,
        kernel: Option<&Kernel>,
    ) {
        let mut changed = visible.cards.items.iter().filter(|card| {
            previous.cards.get(&card.id).is_some_and(|before| !same_config(before, card))
        });
        let Some(after) = changed.next() else { return };
        if changed.next().is_some() || self.0.len() >= MAX_PENDING {
            return;
        }
        let id = &after.id;
        let Some(before) = unique(previous, id) else { return };
        let Some(stored) = unique(confirmed, id) else { return };
        if unique(visible, id).is_none() || !same_card(before, after) || !same_card(stored, before)
            || before.revision.checked_add(1) != Some(after.revision)
        {
            return;
        }
        let mut chain = self.0.iter().filter(|edit| edit.before.id == *id);
        if chain.clone().count() >= MAX_PER_CARD {
            return;
        }
        let prior = chain.next_back();
        if !same_config(prior.map_or(stored, |edit| &edit.after), before) {
            return;
        }
        let Some(kernel) = kernel else { return };
        let states = kernel.plugin_states();
        let Some(owner) = installed(&states, before) else { return };
        if let Some(prior) = prior {
            let Some(PluginRecord::Installed(first)) = prior.expected.get(&before.plugin) else { return };
            if first.same_package(owner) != Some(true) {
                return;
            }
        }
        let (raw, trouble) = source.desktop_before_cleanup();
        if trouble.is_some() || !unique(&raw, id).is_some_and(|card| same_card(card, before)) {
            return;
        }
        self.0.push_back(Arc::new(Configuration {
            before: before.clone(),
            after: after.clone(),
            expected: [(before.plugin.clone(), PluginRecord::Installed(owner.clone()))].into(),
        }));
    }

    pub(super) fn front(&self) -> Option<Arc<Configuration>> {
        self.0.front().cloned()
    }

    pub(super) fn settle(&mut self, confirmed: Option<&Saved>) {
        let Some(sent) = self.0.pop_front() else { return };
        if !confirmed.is_some_and(|latest| has_revision(latest, &sent.after)) {
            self.0.retain(|edit| edit.before.id != sent.before.id);
        }
    }

    pub(super) fn overlay(&mut self, show: &mut Saved) {
        let mut rejected = BTreeSet::new();
        self.0.retain(|edit| {
            if rejected.contains(&edit.before.id) {
                return false;
            }
            if edit.apply(show) {
                return true;
            }
            rejected.insert(edit.before.id.clone());
            false
        });
    }
}

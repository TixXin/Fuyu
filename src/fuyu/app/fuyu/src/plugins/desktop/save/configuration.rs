mod lifetime;

use std::{
    collections::{BTreeSet, VecDeque},
    sync::{Arc, Weak},
};

use app_kernel::{Kernel, PluginRecord, PluginState, PluginStates, Status};
use app_shell_core::desktop::{MOST, cards::Card, settings::Saved};
use app_shell_settings::{DesktopSave, Source};

use super::menu::Approval;
pub(super) use lifetime::Instances;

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

pub(super) struct CardEdit {
    before: Card,
    after: Option<Card>,
    expected: PluginStates,
    kernel: Weak<Kernel>,
    instance: Weak<()>,
    menu: bool,
}

impl CardEdit {
    fn live(&self) -> bool {
        self.instance.strong_count() != 0
    }

    fn same_instance(&self, other: &Self) -> bool {
        self.before.id == other.before.id && self.instance.ptr_eq(&other.instance)
    }

    pub(super) fn waiting_for_position(&self, saved: &Saved) -> bool {
        self.after.is_none() && unique(saved, &self.before.id).is_some_and(|card| {
            card.home != self.before.home || card.frame != self.before.frame
        })
    }

    fn applies_to(&self, card: &Card) -> bool {
        self.live() && same_card(card, &self.before) && same_config(card, &self.before)
            && (!self.menu || (card.click_through == self.before.click_through
                && (self.after.is_some() || *card == self.before)))
    }

    fn apply(&self, saved: &mut Saved) -> bool {
        let id = &self.before.id;
        if !unique(saved, id).is_some_and(|card| self.applies_to(card)) {
            return false;
        }
        let Some(after) = &self.after else {
            return saved.cards.remove(id).is_some();
        };
        if self.menu {
            return saved.cards.set_click_through(id, after.click_through);
        }
        let Some(card) = saved.cards.items.iter_mut().find(|card| card.id == *id) else { return false };
        card.settings.clone_from(&after.settings);
        card.revision = after.revision;
        true
    }

    fn confirmed(&self, latest: &Saved) -> bool {
        if !self.live() {
            return false;
        }
        let Some(after) = &self.after else { return latest.cards.get(&self.before.id).is_none() };
        unique(latest, &after.id).is_some_and(|card| {
            same_card(card, after) && same_config(card, after)
                && (!self.menu || card.click_through == after.click_through)
        })
    }

    pub(super) fn commit(&self, source: &dyn Source, kernel: Option<&Kernel>, original: &Saved) -> Result<DesktopSave, String> {
        if kernel.is_none_or(|kernel| !std::ptr::eq(kernel, self.kernel.as_ptr())) {
            return Ok(DesktopSave::Conflict);
        }
        let mut proposed = original.clone();
        if !self.apply(&mut proposed) {
            return Ok(DesktopSave::Conflict);
        }
        source.set_desktop_card_checked(original, &proposed, &self.before.id, &self.expected, &self.kernel, &self.instance)
    }
}

#[derive(Default)]
pub(super) struct Queue(VecDeque<Arc<CardEdit>>);

impl Queue {
    fn push(&mut self, confirmed: &Saved, source: &dyn Source, instances: &mut Instances, edit: CardEdit) -> bool {
        let before = &edit.before;
        let id = &before.id;
        let returned = instances.returned(id).cloned();
        let Some(stored) = returned.as_ref().or_else(|| unique(confirmed, id)) else { return false };
        let mut chain = self.0.iter().filter(|prior| prior.same_instance(&edit));
        if self.0.len() >= MAX_PENDING || chain.clone().count() >= MAX_PER_CARD {
            return false;
        }
        let previous = if let Some(prior) = chain.next_back() {
            let Some(after) = &prior.after else { return false };
            if !prior.kernel.ptr_eq(&edit.kernel) {
                return false;
            }
            match (prior.expected.get(&before.plugin), edit.expected.get(&before.plugin)) {
                (Some(PluginRecord::Installed(first)), Some(PluginRecord::Installed(next)))
                    if first.same_package(next) == Some(true) && first.runtime == next.runtime
                        && first.since == next.since && first.version == next.version => {}
                (None, None) if prior.menu && edit.menu => {}
                _ => return false,
            }
            after
        } else {
            stored
        };
        if !same_card(stored, before) || !same_config(previous, before)
            || (edit.menu && previous.click_through != before.click_through)
        {
            return false;
        }
        let (raw, trouble) = source.desktop_before_cleanup();
        if trouble.is_some() {
            return false;
        }
        instances.retire_missing(confirmed, &raw);
        if !edit.live() || !instances.bind(id).is_some_and(|current| current.ptr_eq(&edit.instance)) {
            return false;
        }
        self.0.push_back(Arc::new(edit));
        true
    }

    pub(super) fn select(
        &mut self,
        confirmed: &Saved,
        before: &Saved,
        after: &Saved,
        approval: Approval,
        source: &dyn Source,
        instances: &mut Instances,
    ) -> bool {
        let Some((card, instance)) = approval.target(before, after) else { return false };
        self.push(confirmed, source, instances, CardEdit {
            before: card.clone(),
            after: after.cards.get(&card.id).cloned(),
            expected: approval.expected,
            kernel: approval.kernel,
            instance,
            menu: true,
        })
    }

    pub(super) fn observe(
        &mut self,
        confirmed: &Saved,
        previous: &Saved,
        visible: &Saved,
        source: &dyn Source,
        kernel: Option<&Arc<Kernel>>,
        instances: &mut Instances,
    ) {
        let mut changed = visible.cards.items.iter().filter(|card| {
            previous.cards.get(&card.id).is_some_and(|before| !same_config(before, card))
        });
        let Some(after) = changed.next() else { return };
        if changed.next().is_some() || self.0.len() >= MAX_PENDING {
            return;
        }
        let id = &after.id;
        let Some(instance) = instances.bind(id) else { return };
        let Some(before) = unique(previous, id) else { return };
        if unique(visible, id).is_none() || !same_card(before, after)
            || before.revision.checked_add(1) != Some(after.revision)
        {
            return;
        }
        let Some(kernel) = kernel else { return };
        let states = kernel.plugin_states();
        let Some(owner) = installed(&states, before) else { return };
        self.push(confirmed, source, instances, CardEdit {
            before: before.clone(),
            after: Some(after.clone()),
            expected: [(before.plugin.clone(), PluginRecord::Installed(owner.clone()))].into(),
            kernel: Arc::downgrade(kernel),
            instance,
            menu: false,
        });
    }

    pub(super) fn has_removal(&self) -> bool {
        self.0.iter().any(|edit| edit.after.is_none())
    }

    pub(super) fn without_menu(&self, base: &Saved, visible: &mut Saved, instances: &Instances) {
        for edit in &self.0 {
            if !edit.menu {
                continue;
            }
            let id = &edit.before.id;
            if instances.bind(id).is_some_and(|current| !current.ptr_eq(&edit.instance)) {
                continue;
            }
            let Some(original) = base.cards.get(id) else { continue };
            if let Some(card) = visible.cards.items.iter_mut().find(|card| card.id == *id) {
                if same_card(card, original) {
                    card.click_through = original.click_through;
                }
            } else if edit.after.is_none() {
                let mut restored = original.clone();
                if edit.live() {
                    restored.home.clone_from(&edit.before.home);
                    restored.frame = edit.before.frame;
                }
                let mut following = base.cards.items.iter().skip_while(|card| card.id != *id).skip(1);
                let index = following.find_map(|next| visible.cards.items.iter().position(|card| card.id == next.id))
                    .unwrap_or(visible.cards.items.len());
                visible.cards.items.insert(index, restored);
            }
        }
    }

    pub(super) fn front(&self) -> Option<Arc<CardEdit>> {
        self.0.front().cloned()
    }

    pub(super) fn settle(&mut self, confirmed: Option<&Saved>) {
        let Some(sent) = self.0.pop_front() else { return };
        if !confirmed.is_some_and(|latest| sent.confirmed(latest)) {
            self.0.retain(|edit| !sent.same_instance(edit) || (sent.live() && sent.menu && !edit.menu));
        }
    }

    pub(super) fn overlay(&mut self, show: &mut Saved) {
        let mut rejected = BTreeSet::new();
        self.0.retain(|edit| {
            if !edit.live() || rejected.contains(&edit.instance.as_ptr()) {
                return false;
            }
            if edit.apply(show) {
                return true;
            }
            rejected.insert(edit.instance.as_ptr());
            false
        });
    }
}

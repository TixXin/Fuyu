use std::{
    collections::{HashMap, HashSet},
    mem,
    sync::{Arc, OnceLock},
};

use app_kernel::{PluginRecord, PluginState, PluginStates, Status};
use app_kit::{Lang, form::Value};
use app_shell_core::desktop::{cards::Card, settings::Saved};
use gpui::{Context, Task, Window};

use super::{SettingsWindow, Write};
use crate::{DesktopSave, Facts, Source, Word, desktop, spec};

type Receipt = Arc<OnceLock<DesktopSave>>;

#[derive(Clone)]
enum Provider {
    Installed(PluginState),
    Absent,
}

pub(super) struct Batch {
    layout: (Saved, Option<String>),
    providers: HashMap<String, Provider>,
}

impl Batch {
    pub(super) fn initial(source: &dyn Source) -> Self {
        Self { layout: source.desktop_before_cleanup(), providers: HashMap::new() }
    }
}

pub(super) fn load(source: &dyn Source, before: Option<PluginStates>, facts: &Facts) -> Batch {
    let mut batch = Batch::initial(source);
    if let (Some(before), Some(after)) = (before, source.plugin_states()) {
        for card in &facts.cards {
            let id = &card.plugin;
            let (Some(PluginRecord::Installed(first)), Some(PluginRecord::Installed(last))) =
                (before.get(id), after.get(id)) else { continue };
            if first.same_package(last) == Some(true)
                && first.runtime == card.runtime
                && first.version.as_ref() == Some(&card.version)
                && !first.update_pending && !last.update_pending
                && !matches!(card.status, Status::Updating)
                && !matches!(first.status, Some(Status::Updating))
                && !matches!(last.status, Some(Status::Updating))
            {
                batch.providers.insert(id.clone(), Provider::Installed(first.clone()));
            }
        }
        for card in &batch.layout.0.cards.items {
            let id = &card.plugin;
            if !before.contains_key(id) && !after.contains_key(id) && !facts.has_plugin(id)
                && !facts.widgets.iter().any(|offer| offer.key.rsplit_once('#').is_some_and(|(p, _)| p == id))
            {
                batch.providers.insert(id.clone(), Provider::Absent);
            }
        }
    }
    batch
}

#[derive(Default)]
pub(super) struct Edits {
    readable: bool,
    providers: HashMap<String, Provider>,
    numbered: HashSet<String>,
    additions: HashMap<String, Receipt>,
    last: Option<Receipt>,
}

impl Edits {
    pub(super) fn loaded(&mut self, batch: Batch) -> (Saved, Option<String>) {
        self.providers = batch.providers;
        self.read(batch.layout)
    }

    fn read(&mut self, (saved, trouble): (Saved, Option<String>)) -> (Saved, Option<String>) {
        self.readable = trouble.is_none();
        self.numbered.clear();
        for card in &saved.cards.items {
            if !card.id.is_empty() && !self.numbered.insert(card.id.clone()) {
                self.numbered.clear();
                break;
            }
        }
        self.additions.clear();
        self.last = None;
        (saved.cleaned(), trouble)
    }

    fn provider(&self, facts: &Facts, card: &Card, restoring: bool) -> Option<Provider> {
        let provider = self.providers.get(&card.plugin)?;
        if !restoring {
            let key = format!("{}#{}", card.plugin, card.widget);
            if !facts.widgets.iter().any(|offer| offer.key == key) {
                return None;
            }
        }
        match provider {
            Provider::Installed(owner) if owner.declares_widget(&card.widget) == Some(true) => {
                Some(provider.clone())
            }
            Provider::Absent if restoring => Some(Provider::Absent),
            _ => None,
        }
    }
}

fn read(source: &dyn Source, lang: Lang) -> Result<Saved, String> {
    match source.desktop() {
        (saved, None) => Ok(saved),
        (_, Some(_)) => Err(Word::ReadFailed.text(lang).into()),
    }
}

impl SettingsWindow {
    pub(super) fn desktop_write(&mut self, key: &str, value: &Value) -> Option<Write> {
        let lang = self.lang;
        if !self.desktop_edits.readable {
            return Some(Box::new(move |_| Err(Word::ReadFailed.text(lang).into())));
        }
        let mut proposed = self.desktop.clone();
        if !desktop::store(&mut proposed, key, value) || proposed == self.desktop {
            return None;
        }
        let receipt = Receipt::default();
        let added = proposed.cards.items.get_mut(self.desktop.cards.items.len());
        if let Some(card) = added {
            let current = match read(self.source.as_ref(), lang) {
                Ok(saved) => saved,
                Err(why) => {
                    self.desktop_edits.readable = false;
                    return Some(Box::new(move |_| Err(why)));
                }
            };
            if current.cards.made >= proposed.cards.made {
                proposed.cards.made = current.cards.made.saturating_add(1);
                card.id = proposed.cards.made.to_string();
            }
            self.desktop_edits.additions.insert(card.id.clone(), receipt.clone());
        }
        let original = mem::replace(&mut self.desktop, proposed.clone());
        let mut changed = original.cards.items.iter().filter(|&card| proposed.cards.get(&card.id) != Some(card));
        let mut dependencies = Vec::new();
        let identified = changed.clone().all(|card| {
            if let Some(receipt) = self.desktop_edits.additions.get(&card.id) {
                dependencies.push(receipt.clone());
                true
            } else {
                self.desktop_edits.numbered.contains(&card.id)
            }
        });
        let target = changed.next().or_else(|| proposed.cards.items.get(original.cards.items.len()));
        let widget = target.and_then(|card| {
            let restoring = card.click_through
                && proposed.cards.get(&card.id).is_some_and(|next| !next.click_through);
            self.desktop_edits.provider(&self.facts, card, restoring)
        });
        self.desktop_edits.last = Some(receipt.clone());

        Some(Box::new(move |source| {
            let result = if original.cards == proposed.cards {
                source.set_desktop_from(&original, &proposed)?
            } else if !identified || dependencies.iter().any(|prior| prior.get() != Some(&DesktopSave::Saved)) {
                DesktopSave::Conflict
            } else {
                match widget {
                    Some(Provider::Installed(owner)) => {
                        source.set_desktop_widget_from(&original, &proposed, Some(&owner))?
                    }
                    Some(Provider::Absent) => {
                        source.set_desktop_widget_from(&original, &proposed, None)?
                    }
                    None => DesktopSave::Conflict,
                }
            };
            let _ = receipt.set(result);
            match result {
                DesktopSave::Saved | DesktopSave::Unchanged => Ok(None),
                DesktopSave::Conflict => Err(
                    spec::text(
                        lang,
                        "桌面改动有冲突，或无法确认组件来源。其他改动已保留，请核对后重试。",
                        "Conflicting desktop changes or unverified widget source. Other changes were kept. Check the current values.",
                    )
                    .to_string(),
                ),
            }
        }))
    }

    pub(super) fn refresh_desktop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(receipt) = self.desktop_edits.last.clone() else {
            return;
        };
        let before = mem::replace(&mut self.queue, Task::ready(()));
        self.queue = cx.spawn_in(window, async move |this, cx| {
            before.await;
            if !matches!(receipt.get(), Some(DesktopSave::Saved | DesktopSave::Unchanged)) {
                return;
            }
            let _ = this.update_in(cx, |this, window, cx| {
                if !this.desktop_edits.last.as_ref().is_some_and(|last| Arc::ptr_eq(last, &receipt)) {
                    return;
                }
                let layout = this.source.desktop_before_cleanup();
                let (saved, trouble) = this.desktop_edits.read(layout);
                if let Some(why) = trouble {
                    this.say_problem(Word::ReadFailed, &why);
                    cx.notify();
                } else if this.desktop != saved {
                    this.desktop = saved;
                    this.rebuild(window, cx);
                }
            });
        });
    }
}

#[cfg(test)]
mod tests;

use std::{
    collections::HashMap,
    mem,
    sync::{Arc, OnceLock},
};

use app_kit::{Lang, form::Value};
use app_shell_core::desktop::{cards::Card, settings::Saved};
use fuyu_api::PluginRuntime;
use gpui::{Context, Task, Window};

use super::{SettingsWindow, Write};
use crate::{DesktopSave, Facts, Offer, Source, Word, desktop, spec};

type Receipt = Arc<OnceLock<DesktopSave>>;

#[derive(Default)]
pub(super) struct Edits {
    readable: bool,
    additions: HashMap<String, Receipt>,
    last: Option<Receipt>,
}

impl Edits {
    pub(super) fn read(&mut self, readable: bool) {
        self.readable = readable;
        self.additions.clear();
        self.last = None;
    }
}

#[derive(PartialEq)]
struct Widget {
    offer: Option<Offer>,
    owner: Option<(PluginRuntime, String, bool)>,
}

impl Widget {
    fn of(facts: &Facts, card: &Card) -> Self {
        let key = format!("{}#{}", card.plugin, card.widget);
        Self {
            offer: facts.widgets.iter().find(|one| one.key == key).cloned(),
            owner: facts
                .card(&card.plugin)
                .map(|one| (one.runtime, one.version.clone(), one.official)),
        }
    }
}

fn read(source: &dyn Source, lang: Lang) -> Result<Saved, String> {
    match source.desktop() {
        (saved, None) => Ok(saved),
        (_, Some(_)) => Err(Word::ReadFailed.text(lang).into()),
    }
}

fn save(
    source: &dyn Source,
    original: &Saved,
    proposed: &Saved,
    widget: Option<(Card, Widget)>,
    lang: Lang,
) -> Result<DesktopSave, String> {
    let Some((card, expected)) = widget else {
        return source.set_desktop_from(original, proposed);
    };
    let before = original.cards.get(&card.id);
    if (before.is_none() && expected.offer.is_none()) || Widget::of(&source.facts(), &card) != expected {
        return Ok(DesktopSave::Conflict);
    }
    let removing = proposed.cards.get(&card.id).is_none();
    if !removing {
        let latest = read(source, lang)?;
        let replaced = match before {
            None => latest.cards.has(&card.plugin, &card.widget),
            Some(before) => latest.cards.get(&card.id).is_some_and(|now| {
                now.revision < before.revision
                    || (now.revision == before.revision && now.settings != before.settings)
            }),
        };
        if replaced {
            return Ok(DesktopSave::Conflict);
        }
    }
    let result = source.set_desktop_from(original, proposed)?;
    if removing
        && result != DesktopSave::Conflict
        && let (saved, None) = source.desktop()
        && saved.cards.has(&card.plugin, &card.widget)
    {
        return Ok(DesktopSave::Conflict);
    }
    Ok(result)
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
                    self.desktop_edits.read(false);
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
        let changed = original
            .cards
            .items
            .iter()
            .find(|&card| proposed.cards.get(&card.id) != Some(card));
        let dependency = changed.and_then(|card| self.desktop_edits.additions.get(&card.id).cloned());
        let target = changed.or_else(|| proposed.cards.items.get(original.cards.items.len()));
        let widget = target.map(|card| (card.clone(), Widget::of(&self.facts, card)));
        self.desktop_edits.last = Some(receipt.clone());

        Some(Box::new(move |source| {
            let result = if dependency.is_some_and(|prior| prior.get() != Some(&DesktopSave::Saved)) {
                DesktopSave::Conflict
            } else {
                save(source, &original, &proposed, widget, lang)?
            };
            let _ = receipt.set(result);
            match result {
                DesktopSave::Saved | DesktopSave::Unchanged => Ok(None),
                DesktopSave::Conflict => Err(
                    spec::text(
                        lang,
                        "发生冲突的桌面改动。其他改动已保留，请核对最新值。",
                        "Conflicting desktop changes. Other changes were kept. Check the current values.",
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
                let (saved, trouble) = this.source.desktop();
                this.desktop_edits.read(trouble.is_none());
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

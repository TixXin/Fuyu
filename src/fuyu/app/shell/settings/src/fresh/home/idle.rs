use app_kit::{Lang, form::{Field, Section}};
use gpui::{Context, Window};

use super::{super::undo::UndoOf, FreshSettings, pages};
use crate::{Offer, Word, pages as old, row, spec::said};

const WHERE: &str = "bar_items.";

fn item(field: &Field) -> Option<&str> {
    field.key.strip_prefix(row::PREFIX)?.strip_prefix(WHERE)
}

impl FreshSettings {
    pub(in crate::fresh) fn idle_sections(&self, lang: Lang) -> Vec<Section> {
        let (board, facts) = (&self.stage.board, &self.known.facts);
        if board.invalid || self.stage.unreadable || self.stage.island.is_none() {
            return Vec::new();
        }
        let sections = old::find("bar").map(|page| page.sections(&self.known.now(lang))).unwrap_or_default();
        let fields: Vec<_> = sections.into_iter().flat_map(|section| section.fields)
            .filter(|field| item(field).is_some_and(|id| board.is_idle(id, &facts.bar)))
            .map(|mut field| {
                let offer = item(&field).and_then(|id| facts.bar.iter().find(|offer| offer.key == id));
                let is_twin = |offer: &&Offer| facts.bar.iter().any(|other| other.plugin() != offer.plugin() && said(&other.title, lang) == said(&offer.title, lang));
                let apart = offer.filter(is_twin).and_then(|offer| facts.told_apart(facts.card(offer.plugin())?, |_| true, lang));
                if let Some(apart) = apart {
                    field.title = format!("{} · {apart}", field.title).into();
                }
                field
            })
            .collect();
        if fields.is_empty() {
            return Vec::new();
        }
        vec![Section { title: Word::IdleItems.shared(lang), hint: Word::IdleItemsHelp.shared(lang), fields }]
    }

    pub(in crate::fresh) fn forget_bar_undo(&mut self) {
        self.stage.undo.clear();
        self.cannot_undo(UndoOf::Bar);
    }

    pub(in crate::fresh) fn idle_placed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at == pages::HOME && !self.stage.busy {
            self.stage.committed = Some(self.known.island.bar_items.clone());
            self.sync_home(window, cx);
        }
    }

    pub(super) fn follow_idle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != pages::HOME || !self.loaded {
            return;
        }
        let offers = &self.known.facts.bar;
        let has_island = !self.stage.board.invalid && !self.stage.unreadable && self.stage.island.is_some();
        let idle: Vec<String> = offers.iter().filter(|offer| has_island && self.stage.board.is_idle(&offer.key, offers)).map(|offer| offer.key.clone()).collect();
        if self.stage.idle != idle {
            self.stage.idle = idle;
            self.fill(window, cx);
        }
    }
}

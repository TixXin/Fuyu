use futures::{FutureExt, future::Shared};
use gpui::{Context, Task};

use app_kit::{Lang, side_nav::NavSection};

use super::{Panels, docks, gestures, marks, restore_scope};
use crate::{
    fresh::{FreshSettings, SettingsLayout, known::Known, pages},
    search::text::Spells,
};

#[derive(Default)]
pub(super) struct Looking {
    asked: u64,
    running: Option<Shared<Task<()>>>,
}

pub(in crate::fresh) struct Ask {
    asked: u64,
    lang: Lang,
    layout: SettingsLayout,
    spells: Spells,
}

pub(in crate::fresh) struct Found {
    asked: u64,
    index: pages::Index,
    changes: Vec<NavSection>,
}

impl Ask {
    pub(in crate::fresh) fn read(self, known: &Known) -> Found {
        let (index, changes) = pages::Index::read(known, self.lang, &self.layout, &self.spells);
        Found { asked: self.asked, index, changes }
    }
}

impl Panels {
    pub(in crate::fresh) fn ask(&self) -> Ask {
        Ask { asked: self.looking.asked, lang: self.lang, layout: self.layout.clone(), spells: self.spells.clone() }
    }

    pub(in crate::fresh) fn reindexing(&self) -> Option<Shared<Task<()>>> {
        self.looking.running.clone()
    }

    pub(in crate::fresh) fn look_again(&mut self, cx: &mut Context<FreshSettings>) {
        self.looking.asked += 1;
        if self.looking.running.is_some() {
            return;
        }
        let task = cx.spawn(async move |this, cx| loop {
            let Ok((ask, known)) = this.update(cx, |this, _| (this.panels.ask(), this.known.to_look_in())) else { return };
            let found = cx.background_spawn(async move { ask.read(&known) }).await;
            let done = this.update(cx, |this, cx| {
                let is_new = this.panels.looking.asked == found.asked;
                if is_new {
                    this.panels.looking.running = None;
                    this.panels.show_found(found, &this.known, cx);
                }
                is_new
            });
            if done.unwrap_or(true) {
                return;
            }
        });
        self.looking.running = Some(task.shared());
    }

    pub(in crate::fresh) fn adopt(&mut self, found: Found, known: &Known, cx: &mut Context<FreshSettings>) {
        if found.asked != self.looking.asked {
            self.look_again(cx);
            return;
        }
        if self.looking.running.take().is_some() {
            self.looking.asked += 1;
        }
        self.show_found(found, known, cx);
    }

    fn show_found(&mut self, found: Found, known: &Known, cx: &mut Context<FreshSettings>) {
        (self.index, self.changes) = (found.index, found.changes);
        gestures::changed_rows(&mut self.changes, known, self.lang);
        self.docks = docks::changed_rows(&mut self.changes, known, self.lang);
        self.restore.rebuild(&mut self.changes, &self.index, known, self.lang);
        self.has_page_only = restore_scope::mark(&mut self.changes, self.lang);
        self.marks = marks::read(known, self.lang);
        self.pages.take();
        self.changed.update(cx, |list, cx| {
            if !self.changes.iter().flat_map(|group| &group.items).any(|row| row.id == *list.picked()) {
                list.clear(cx);
            }
        });
        self.find(false, cx);
        self.jump(cx);
    }

    #[cfg(test)]
    pub(in crate::fresh) fn rounds(&self) -> u64 {
        self.looking.asked
    }
}

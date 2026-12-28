mod configuration;

use std::{rc::Rc, sync::Arc};

use app_kernel::Kernel;
use app_shell_core::desktop::{edit::merge, settings::Saved};
use app_shell_settings::{DesktopSave, Source};
use app_shell_ui::desktop::Desktop;
use gpui::{App, Entity};

use super::Bridge;
use configuration::{Configuration, Queue, layout_only};

pub(super) enum Write {
    Source(Arc<dyn Source>),
    Callback(Rc<dyn Fn(Saved)>),
}

enum Edit {
    Card(Arc<Configuration>),
    Layout(Saved),
    Read,
}

struct Job {
    original: Saved,
    edit: Edit,
}

impl Job {
    fn layout(&self) -> &Saved {
        match &self.edit {
            Edit::Layout(submitted) => submitted,
            _ => &self.original,
        }
    }

    fn commit(&self, store: &dyn Source) -> Result<DesktopSave, String> {
        match &self.edit {
            Edit::Card(card) => card.commit(store, &self.original),
            Edit::Layout(layout) => store.set_desktop_from(&self.original, layout),
            Edit::Read => Ok(DesktopSave::Unchanged),
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    confirmed: Option<Saved>,
    observed: Option<Saved>,
    cards: Queue,
    writing: bool,
    failed_layout: Option<Saved>,
}

impl State {
    pub(super) fn receive(&mut self, saved: &Saved) -> bool {
        if self.writing || self.confirmed.as_ref() == Some(saved) {
            return false;
        }
        self.confirmed = Some(saved.clone());
        self.observed = None;
        self.failed_layout = None;
        true
    }

    fn observe(&mut self, visible: Saved, store: &dyn Source, kernel: Option<&Kernel>) -> Option<Job> {
        if let Some(confirmed) = &self.confirmed {
            let previous = self.observed.as_ref().unwrap_or(confirmed);
            self.cards.observe(confirmed, previous, &visible, store, kernel);
        }
        let next = self.next(&visible, false);
        self.observed = Some(visible);
        next
    }

    fn begin(&mut self, proposed: &Saved) -> Option<Saved> {
        let original = self.confirmed.as_ref()?;
        if self.writing || original == proposed || self.failed_layout.as_ref() == Some(proposed) {
            return None;
        }
        self.writing = true;
        self.failed_layout = None;
        Some(original.clone())
    }

    fn next(&mut self, visible: &Saved, layout_first: bool) -> Option<Job> {
        if self.confirmed.is_none() && !self.writing {
            self.writing = true;
            return Some(Job { original: visible.clone(), edit: Edit::Read });
        }
        let original = self.begin(visible)?;
        let layout = layout_only(&original, visible);
        let edit = match self.cards.front() {
            Some(card) if !layout_first || layout == original => Edit::Card(card),
            _ if layout != original => Edit::Layout(layout),
            _ => Edit::Read,
        };
        Some(Job { original, edit })
    }

    fn finish(
        &mut self,
        submitted: &Saved,
        visible: &Saved,
        latest: Saved,
        result: Result<DesktopSave, String>,
    ) -> Saved {
        self.writing = false;
        let original = self.confirmed.replace(latest.clone());
        let pending = layout_only(submitted, visible);
        if result == Ok(DesktopSave::Conflict) {
            log::warn!("desktop: a concurrent edit took precedence");
        }
        let show = if pending == *submitted {
            latest
        } else {
            let mut base = submitted.clone();
            if result.is_err() && let Some(original) = original {
                for card in &mut base.cards.items {
                    if let Some(next) = pending.cards.get(&card.id)
                        && (card.frame != next.frame || card.home != next.home)
                        && let Some(before) = original.cards.get(&card.id)
                    {
                        card.home.clone_from(&before.home);
                        card.frame = before.frame;
                    }
                }
            }
            match merge(&base, &latest, &pending) {
                Ok(merged) => {
                    if merged.conflict {
                        log::warn!("desktop: a pending edit conflicted with the latest settings");
                    }
                    merged.desktop
                }
                Err(error) => {
                    log::warn!("desktop: could not apply pending changes: {error}");
                    latest
                }
            }
        };
        self.display(show)
    }

    fn display(&mut self, mut show: Saved) -> Saved {
        self.cards.overlay(&mut show);
        self.observed = (self.confirmed.as_ref() != Some(&show)).then(|| show.clone());
        show
    }
}

fn snapshot(desktop: &Entity<Desktop>, cx: &App) -> Saved {
    let now = desktop.read(cx);
    Saved { settings: now.settings(), cards: now.cards().clone() }
}

impl Bridge {
    pub(in super::super) fn save_desktop(&self, desktop: &Entity<Desktop>, cx: &mut App) {
        let (job, store) = {
            let mut desks = self.desktop.borrow_mut();
            let Some(desk) = desks.as_mut() else { return };
            if desk.desktop.entity_id() != desktop.entity_id() {
                return;
            }
            let proposed = snapshot(desktop, cx);
            let source = match &desk.write {
                Write::Source(source) => Arc::clone(source),
                Write::Callback(save) => {
                    let save = Rc::clone(save);
                    drop(desks);
                    return save(proposed);
                }
            };
            let Some(job) = desk.state.observe(proposed, source.as_ref(), self.kernel().as_deref()) else { return };
            (job, source)
        };
        self.dispatch_desktop(desktop, job, store, cx);
    }

    fn dispatch_desktop(&self, desktop: &Entity<Desktop>, job: Job, store: Arc<dyn Source>, cx: &mut App) {
        let (me, desktop) = (self.me.clone(), desktop.clone());
        cx.spawn(async move |cx| {
            let current = me.upgrade().and_then(|bridge| bridge.desktop());
            if current.is_none_or(|now| now.entity_id() != desktop.entity_id()) {
                return;
            }
            let (job, result) = cx.background_executor().spawn(async move {
                let result = job.commit(store.as_ref())
                    .inspect_err(|error| log::warn!("desktop was not saved: {error}"));
                (job, result)
            }).await;
            let Some(bridge) = me.upgrade() else { return };
            cx.update(|cx| bridge.desktop_saved(&desktop, &job, result, cx));
        })
        .detach();
    }

    fn desktop_saved(
        &self,
        desktop: &Entity<Desktop>,
        job: &Job,
        result: Result<DesktopSave, String>,
        cx: &mut App,
    ) {
        let (show, next, failed) = {
            let mut desk = self.desktop.borrow_mut();
            let Some(desk) = desk.as_mut() else { return };
            if desk.desktop.entity_id() != desktop.entity_id() {
                return;
            }
            let Write::Source(source) = &desk.write else { return };
            let (latest, trouble) = source.desktop();
            let failed = result.is_err() || trouble.is_some();
            let state = &mut desk.state;
            let sent_card = matches!(job.edit, Edit::Card(_));
            if sent_card {
                let accepted = trouble.is_none() && matches!(result, Ok(DesktopSave::Saved | DesktopSave::Unchanged));
                state.cards.settle(accepted.then_some(&latest));
            }
            let show = if let Some(error) = trouble {
                log::warn!("desktop could not be fully read: {error}");
                state.writing = false;
                let Some(confirmed) = state.confirmed.clone() else { return };
                state.display(confirmed)
            } else {
                state.finish(job.layout(), &snapshot(desktop, cx), latest, result)
            };
            let next = state.next(&show, sent_card).map(|job| (job, Arc::clone(source)));
            (show, next, failed)
        };
        self.show_desktop(desktop, show, cx);
        if let Some((job, store)) = next {
            self.dispatch_desktop(desktop, job, store, cx);
        } else if failed {
            if let Some(desk) = self.desktop.borrow_mut().as_mut()
                && desk.desktop.entity_id() == desktop.entity_id()
            {
                desk.state.failed_layout = Some(snapshot(desktop, cx));
            }
        } else {
            self.first_cards(cx);
        }
    }
}

#[cfg(test)]
mod tests;

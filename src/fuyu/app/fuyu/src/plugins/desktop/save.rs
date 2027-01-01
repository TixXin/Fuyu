mod configuration;
mod moves;
mod origin;

use std::{rc::Rc, sync::{Arc, Weak}};

use app_kernel::Kernel;
use app_shell_core::desktop::{cards::Card, edit::merge, frame::Frame, ground::Home, settings::Saved};
use app_shell_settings::{DesktopSave, Source};
use app_shell_ui::desktop::Desktop;
use futures::channel::oneshot;
use gpui::{App, Entity};

use super::{Bridge, drag, menu};
use configuration::{CardEdit, Instances, Queue, layout_only};
use moves::Moves;

pub(super) enum Write {
    Source(Arc<dyn Source>),
    Callback(Rc<dyn Fn(Saved)>),
}

enum Edit {
    Card(Arc<CardEdit>),
    Layout(Saved, Moves, Arc<()>),
    Read,
    Recover(Option<oneshot::Receiver<()>>),
}

struct Job {
    original: Saved,
    edit: Edit,
}

struct Failure {
    shown: Saved,
    unreadable: Option<Arc<dyn Source>>,
}

impl Job {
    fn layout(&self) -> &Saved {
        match &self.edit {
            Edit::Layout(submitted, ..) => submitted,
            _ => &self.original,
        }
    }

    fn commit(&mut self, store: &dyn Source, kernel: Option<&Kernel>) -> Result<DesktopSave, String> {
        match &mut self.edit {
            Edit::Card(card) => card.commit(store, kernel, &self.original),
            Edit::Layout(layout, moves, _) => moves.commit(store, kernel, &self.original, layout),
            Edit::Read | Edit::Recover(_) => Ok(DesktopSave::Unchanged),
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(super) picking: Option<menu::Picking>,
    instances: Instances,
    confirmed: Option<Saved>,
    observed: Option<Saved>,
    cards: Queue,
    moves: Moves,
    layout_receipt: Option<Arc<()>>,
    wake: Option<oneshot::Sender<()>>,
    writing: bool,
    failure: Option<Failure>,
}

impl State {
    pub(super) fn landed(&mut self, id: &str, from: (Home, Frame), to: (Home, Frame), origin: drag::Origin) {
        self.moves.land(id, from, to, origin, self.layout_receipt.is_some());
        self.wake();
    }

    pub(super) fn candidates(&self, plugin: &str, widget: &str) -> Vec<(Card, Weak<()>)> {
        let Some(visible) = self.observed.as_ref().or(self.confirmed.as_ref()) else { return Vec::new() };
        visible.cards.items.iter().filter(|card| card.plugin == plugin && card.widget == widget)
            .filter_map(|card| Some((card.clone(), self.instances.bind(&card.id)?)))
            .collect()
    }

    fn confirm(&mut self, saved: &Saved) -> Option<Saved> {
        self.instances.confirm(self.confirmed.as_ref(), saved);
        self.confirmed.replace(saved.clone())
    }

    fn wake(&mut self) {
        if let Some(wake) = self.wake.take() {
            let _ = wake.send(());
        }
    }

    pub(super) fn wait_for_a_real_read(&mut self, saved: &Saved, store: &dyn Source) -> bool {
        let pending = self.writing || !self.moves.is_empty();
        let Some(confirmed) = self.confirmed.as_ref().filter(|base| pending && saved.cards.made < base.cards.made) else {
            return false;
        };
        let (raw, trouble) = store.desktop_before_cleanup();
        let doubtful = trouble.is_some() || raw.cards.made >= confirmed.cards.made;
        if doubtful {
            self.wake();
        }
        doubtful
    }

    pub(super) fn receive(&mut self, saved: &Saved) -> bool {
        self.wake();
        if self.writing || !self.moves.is_empty() {
            if let Some(confirmed) = &self.confirmed {
                self.instances.receive(confirmed, self.observed.as_ref().unwrap_or(confirmed), saved);
            }
            return false;
        }
        if self.confirmed.as_ref() == Some(saved) && self.instances.complete(saved) {
            self.publish(Some(saved));
            return false;
        }
        if let Some(store) = self.failure.as_ref().and_then(|failure| failure.unreadable.as_ref()) {
            let (current, trouble) = store.desktop();
            if trouble.is_some() || current != *saved {
                return false;
            }
        }
        self.confirm(saved);
        self.publish(Some(saved));
        self.observed = None;
        self.moves = Moves::default();
        self.failure = None;
        true
    }

    pub(super) fn select(&mut self, before: &Saved, after: &Saved, approval: menu::Approval, source: &dyn Source) -> bool {
        let Some(confirmed) = &self.confirmed else { return false };
        let selected = self.cards.select(confirmed, before, after, approval, source, &mut self.instances);
        if selected && self.cards.has_removal() {
            self.publish(Some(after));
        }
        selected
    }

    fn observe(&mut self, visible: Saved, store: &dyn Source, kernel: Option<&Arc<Kernel>>) -> Option<Job> {
        let refresh = self.failure.as_ref().is_some_and(|failure| {
            failure.unreadable.is_some() && failure.shown != visible
        });
        if let Some(confirmed) = &self.confirmed {
            let previous = self.observed.as_ref().unwrap_or(confirmed);
            self.instances.observe(previous, &visible);
            self.cards.observe(confirmed, previous, &visible, store, kernel, &mut self.instances);
            let owners = kernel.map(|kernel| (kernel, &self.instances));
            if self.cards.has_removal() {
                let (mut old, mut new) = (previous.clone(), visible.clone());
                self.cards.without_menu(confirmed, &mut old, &self.instances);
                self.cards.without_menu(confirmed, &mut new, &self.instances);
                self.moves.observe(confirmed, &old, &new, store, owners, true);
            } else {
                let recoverable = self.writing || refresh || self.cards.front().is_some();
                self.moves.observe(confirmed, previous, &visible, store, owners, recoverable);
            }
            if previous != &visible {
                self.wake();
            }
        }
        let next = if refresh && self.confirmed.as_ref().is_some_and(|base| Moves::changed(base, &visible)) {
            self.recover(false)
        } else if refresh {
            self.begin(&visible).map(|original| Job { original, edit: Edit::Read })
        } else {
            self.next(&visible, None)
        };
        if next.is_none() && !self.writing {
            self.moves = Moves::default();
        }
        self.observed = Some(visible);
        next
    }

    fn recover(&mut self, wait: bool) -> Option<Job> {
        if self.writing {
            return None;
        }
        let original = self.confirmed.clone()?;
        self.writing = true;
        self.failure = None;
        let signal = wait.then(|| {
            let (send, receive) = oneshot::channel();
            self.wake = Some(send);
            receive
        });
        Some(Job { original, edit: Edit::Recover(signal) })
    }

    fn begin(&mut self, proposed: &Saved) -> Option<Saved> {
        let original = self.confirmed.as_ref()?;
        if self.writing || (self.cards.front().is_none()
            && (original == proposed || self.failure.as_ref().is_some_and(|f| f.shown == *proposed)))
        {
            return None;
        }
        self.writing = true;
        self.failure = None;
        Some(original.clone())
    }

    fn next(&mut self, visible: &Saved, after: Option<&Edit>) -> Option<Job> {
        if self.confirmed.is_none() && !self.writing {
            self.writing = true;
            return Some(Job { original: visible.clone(), edit: Edit::Read });
        }
        let original = self.begin(visible)?;
        let mut layout = layout_only(&original, visible);
        self.cards.without_menu(&original, &mut layout, &self.instances);
        let recovered = matches!(after, Some(Edit::Recover(_)));
        let layout_first = recovered || matches!(after, Some(Edit::Card(_)));
        let edit = match self.cards.front() {
            Some(card) if layout == original || (!layout_first && !card.waiting_for_position(&original)) => Edit::Card(card),
            _ if layout != original => {
                let receipt = Arc::new(());
                self.layout_receipt = Some(receipt.clone());
                Edit::Layout(layout, std::mem::take(&mut self.moves), receipt)
            }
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
        let original = self.confirm(&latest);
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
        if let Some(confirmed) = &self.confirmed {
            self.moves.retain_pending(confirmed, &show, result.is_err());
        }
        self.display(show, true)
    }

    fn display(&mut self, mut show: Saved, readable: bool) -> Saved {
        self.cards.overlay(&mut show);
        self.publish(readable.then_some(&show));
        self.observed = (self.confirmed.as_ref() != Some(&show)).then(|| show.clone());
        show
    }

    fn unreadable(
        &mut self,
        job: &Job,
        visible: &Saved,
        write_failed: bool,
        kernel: Option<&Kernel>,
    ) -> Option<(Saved, Option<Job>)> {
        self.writing = false;
        let mut show = self.confirmed.clone()?;
        let recovering = matches!(job.edit, Edit::Recover(_));
        if !recovering {
            let base = if write_failed { &job.original } else { job.layout() };
            self.moves.retain_pending(base, visible, write_failed);
        }
        self.moves.preview(&mut show, visible, kernel);
        let show = self.display(show, false);
        let next = if self.moves.is_empty() && self.cards.front().is_none() {
            None
        } else {
            self.recover(recovering)
        };
        Some((show, next))
    }
}

fn snapshot(desktop: &Entity<Desktop>, cx: &App) -> Saved {
    let now = desktop.read(cx);
    Saved { settings: now.settings(), cards: now.cards().clone() }
}

impl Bridge {
    pub(super) fn reread_desktop(&self, desktop: &Entity<Desktop>, cx: &mut App) {
        let (job, store) = {
            let mut desks = self.desktop.borrow_mut();
            let Some(desk) = desks.as_mut().filter(|desk| desk.desktop == *desktop) else { return };
            let Write::Source(store) = &desk.write else { return };
            desk.state.wake();
            let Some(job) = desk.state.recover(false) else { return };
            (job, Arc::clone(store))
        };
        self.dispatch_desktop(desktop, job, store, cx);
    }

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
                    let pending = std::mem::take(&mut desk.state.moves);
                    let Some(original) = desk.state.confirmed.as_ref().filter(|_| !pending.is_empty()) else {
                        drop(desks);
                        return save(proposed);
                    };
                    let checked = pending.checked(self.kernel().as_deref(), original, &proposed, Some(original));
                    let changed = checked != *original;
                    desk.state.confirm(&checked);
                    drop(desks);
                    if checked != proposed {
                        self.show_desktop(desktop, checked.clone(), cx);
                    }
                    if changed {
                        save(checked);
                    }
                    return;
                }
            };
            let Some(job) = desk.state.observe(proposed, source.as_ref(), self.kernel().as_ref()) else { return };
            (job, source)
        };
        self.dispatch_desktop(desktop, job, store, cx);
    }

    fn dispatch_desktop(&self, desktop: &Entity<Desktop>, mut job: Job, store: Arc<dyn Source>, cx: &mut App) {
        let (me, desktop) = (self.me.clone(), desktop.clone());
        cx.spawn(async move |cx| {
            if let Edit::Recover(signal) = &mut job.edit {
                if let Some(wait) = signal.take() && wait.await.is_err() {
                    return;
                }
                let Some(bridge) = me.upgrade() else { return };
                cx.update(|cx| bridge.desktop_saved(&desktop, &job, Ok(DesktopSave::Unchanged), cx));
                return;
            }
            let current = me.upgrade().and_then(|bridge| bridge.desktop());
            if current.is_none_or(|now| now.entity_id() != desktop.entity_id()) {
                return;
            }
            let kernel = me.upgrade().and_then(|bridge| bridge.kernel());
            let (job, result) = cx.background_executor().spawn(async move {
                let result = job.commit(store.as_ref(), kernel.as_deref())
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
        let (show, next, failed, unreadable) = {
            let mut desk = self.desktop.borrow_mut();
            let Some(desk) = desk.as_mut() else { return };
            if desk.desktop.entity_id() != desktop.entity_id() {
                return;
            }
            let Write::Source(source) = &desk.write else { return };
            let state = &mut desk.state;
            match (&state.layout_receipt, &job.edit) {
                (Some(current), Edit::Layout(_, _, sent)) if Arc::ptr_eq(sent, current) => state.layout_receipt = None,
                (Some(_), _) | (_, Edit::Layout(..)) => return,
                _ => {}
            }
            if let Edit::Card(sent) = &job.edit
                && state.cards.front().is_none_or(|front| !Arc::ptr_eq(sent, &front))
            {
                return;
            }
            let mut visible = snapshot(desktop, cx);
            state.cards.without_menu(job.layout(), &mut visible, &state.instances);
            if let Edit::Layout(sent, rejected, _) = &job.edit {
                state.moves.discard_rejected(rejected, sent, &mut visible);
            }
            let recovering = matches!(job.edit, Edit::Recover(_));
            let (latest, mut trouble) = source.desktop();
            let raw = if recovering && trouble.is_none() && !state.moves.is_empty() {
                let (raw, error) = source.desktop_before_cleanup();
                trouble = error;
                Some(raw)
            } else {
                None
            };
            let unreadable = trouble.is_some();
            let failed = result.is_err() || unreadable;
            let sent_card = matches!(job.edit, Edit::Card(_));
            if sent_card {
                let accepted = trouble.is_none() && matches!(result, Ok(DesktopSave::Saved | DesktopSave::Unchanged));
                state.cards.settle(accepted.then_some(&latest));
            }
            let (show, next) = if let Some(error) = trouble {
                log::warn!("desktop could not be fully read: {error}");
                let Some(outcome) = state.unreadable(job, &visible, result.is_err(), self.kernel().as_deref()) else { return };
                outcome
            } else {
                let show = if recovering {
                    let mut base = job.original.clone();
                    let proposed = state.moves.proposal(
                        &mut base, &visible, &latest, raw.as_ref().unwrap_or(&latest), self.kernel().as_deref(),
                    );
                    state.finish(&base, &proposed, latest, result)
                } else {
                    state.finish(job.layout(), &visible, latest, result)
                };
                let next = state.next(&show, Some(&job.edit));
                (show, next)
            };
            (show, next.map(|job| (job, Arc::clone(source))), failed, unreadable)
        };
        self.show_desktop(desktop, show, cx);
        if let Some((job, store)) = next {
            if matches!(job.edit, Edit::Recover(Some(_)))
                && let Some(desk) = self.desktop.borrow_mut().as_mut()
                && desk.desktop.entity_id() == desktop.entity_id()
            {
                desk.state.observed = Some(snapshot(desktop, cx));
            }
            self.dispatch_desktop(desktop, job, store, cx);
        } else if failed {
            if let Some(desk) = self.desktop.borrow_mut().as_mut()
                && desk.desktop.entity_id() == desktop.entity_id()
                && let Write::Source(source) = &desk.write
            {
                desk.state.failure = Some(Failure {
                    shown: snapshot(desktop, cx),
                    unreadable: unreadable.then(|| Arc::clone(source)),
                });
            }
        } else {
            self.first_cards(cx);
        }
    }
}

#[cfg(test)]
mod tests;

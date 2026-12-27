mod feedback;
#[cfg(test)]
mod tests;

use std::{cell::RefCell, collections::VecDeque, rc::Rc, sync::Arc};

use app_kernel::Preferences;
use app_kit::form::Value::Flag;
use app_shell_core::{arbiter::notices::{Demotions, Notices}, settings::IslandSettings, tray::Deed};
use app_shell_settings::{BehaviorError, BehaviorSnapshot, Desk, Source};
use futures::channel::mpsc::UnboundedSender;
use gpui::AsyncApp;

use super::{Event, Front};
use crate::{plugins::Bridge, tastes::ISLAND};

const KEY: &str = "island/scenes.quiet_in_fullscreen";
type Snapshot = Result<BehaviorSnapshot, BehaviorError>;

fn value(snapshot: &Snapshot) -> Result<bool, BehaviorError> {
    let original = snapshot.as_ref().map_err(|error| *error)?;
    match original.value(KEY)? {
        Flag(on) => Ok(on),
        _ => Err(BehaviorError::InvalidData),
    }
}

pub struct IslandRead {
    ticket: Arc<()>,
    settings: IslandSettings,
    original: Snapshot,
    notices: Notices,
    demotions: Demotions,
}

impl IslandRead {
    fn new(ticket: Arc<()>, kept: &Preferences, desk: &Desk) -> Self {
        let (settings, original) = read(kept, desk);
        Self { ticket, settings, original, notices: desk.notices().0, demotions: desk.notice_demotions() }
    }
}

fn read(kept: &Preferences, desk: &Desk) -> (IslandSettings, Snapshot) {
    let (settings, trouble) = kept.read::<IslandSettings>(ISLAND);
    if trouble.is_some() {
        log::warn!("some island settings could not be read and use defaults");
    }
    let mut settings = settings.cleaned();
    let original = desk.read_behavior();
    if let Ok(on) = value(&original) {
        settings.scenes.quiet_in_fullscreen = on;
    }
    (settings, original)
}

struct Report {
    latest: Snapshot,
    result: Result<bool, BehaviorError>,
}

fn save(desk: &Desk, before: Snapshot, target: bool) -> Report {
    let original = match before {
        Ok(original) => original,
        Err(error) => return Report { latest: desk.read_behavior(), result: Err(error) },
    };
    let receipt = desk.edit_behavior(&original, KEY, &Flag(target));
    Report { latest: receipt.latest, result: receipt.result.map(|_| target) }
}

#[derive(Default)]
struct Queue {
    original: Option<Snapshot>,
    reading: Option<Arc<()>>,
    reload: bool,
    busy: bool,
    waiting: VecDeque<bool>,
    finished: Option<Result<bool, BehaviorError>>,
    warning_number: u64,
    warning: Option<(bool, Rc<feedback::Current>)>,
}

impl Queue {
    fn display(&mut self, snapshot: Snapshot, on: bool) {
        if self.warning.as_ref().is_some_and(|(previous, _)| *previous != on) {
            self.warning = None;
        }
        self.original = Some(snapshot);
    }

    fn request(&mut self, reload: bool) -> Option<Arc<()>> {
        self.reload |= reload;
        if self.busy {
            return None;
        }
        let ticket = Arc::new(());
        self.reading = Some(Arc::clone(&ticket));
        Some(ticket)
    }

    fn start(&mut self, target: bool) -> bool {
        if self.busy {
            self.waiting.push_back(target);
            return false;
        }
        self.busy = true;
        self.reading = None;
        self.finished = None;
        self.warning = None;
        true
    }

    fn next(&mut self, report: Report) -> Option<bool> {
        self.original = Some(report.latest);
        if let Some(target) = self.waiting.pop_front() {
            return Some(target);
        }
        self.busy = false;
        self.finished = Some(report.result);
        None
    }

    fn take_result(&mut self, on: bool) -> Option<Result<(), BehaviorError>> {
        let reload = std::mem::take(&mut self.reload);
        let Some(result) = self.finished.take() else { return reload.then_some(Ok(())) };
        if let Some(original) = &self.original && let Err(error) = value(original) {
            return Some(Err(error));
        }
        Some(result.and_then(|target| {
            if target == on {
                Ok(())
            } else {
                Err(BehaviorError::Conflict)
            }
        }))
    }
}

#[derive(Default)]
pub(in crate::app) struct Quiet(Rc<RefCell<Queue>>);

impl Quiet {
    pub(in crate::app) fn listen(bridge: &Bridge, events: UnboundedSender<Event>) -> Self {
        let quiet = Self::default();
        let queue = Rc::downgrade(&quiet.0);
        bridge.on_tray_deed(move |deed, _| {
            if let Deed::Quiet(on) = deed {
                let Some(queue) = queue.upgrade() else { return };
                if !queue.borrow_mut().start(on) {
                    return;
                }
            }
            drop(events.unbounded_send(Event::TrayDeed(deed)));
        });
        quiet
    }

    pub(in crate::app) async fn initial(&self, kept: Preferences, desk: Arc<Desk>, cx: &AsyncApp) -> IslandSettings {
        let (settings, original) = cx.background_executor().spawn(async move { read(&kept, &desk) }).await;
        self.0.borrow_mut().display(original, settings.scenes.quiet_in_fullscreen);
        settings
    }

    pub(in crate::app) fn pending(&self) -> bool {
        let queue = self.0.borrow();
        queue.busy || queue.reading.is_some() || queue.finished.is_some()
    }

    pub(in crate::app) fn accept(&self, read: IslandRead) -> Option<(IslandSettings, bool, Notices, Demotions)> {
        let mut queue = self.0.borrow_mut();
        if !Arc::ptr_eq(queue.reading.as_ref()?, &read.ticket) {
            return None;
        }
        queue.reading = None;
        let on = read.settings.scenes.quiet_in_fullscreen;
        queue.display(read.original, on);
        Some((read.settings, on, read.notices, read.demotions))
    }

    pub(super) fn save(&self, mut target: bool, desk: Arc<Desk>, events: UnboundedSender<Event>, cx: &mut AsyncApp) {
        let queue = Rc::clone(&self.0);
        cx.spawn(async move |cx| {
            loop {
                let writer = Arc::clone(&desk);
                let before = queue.borrow_mut().original.take().unwrap_or(Err(BehaviorError::Unavailable));
                let work = cx.background_executor().spawn(async move { save(&writer, before, target) });
                let report = work.await;
                let Some(next) = queue.borrow_mut().next(report) else { break };
                target = next;
            }
            drop(events.unbounded_send(Event::Tastes));
        }).detach();
    }
}

impl Front {
    pub(in crate::app) fn read_island(&self, reload: bool, cx: &AsyncApp) {
        let Some(ticket) = self.quiet.0.borrow_mut().request(reload) else { return };
        let (desk, kept, events) = (self.settings.desk(), self.tastes.kept(), self.events.clone());
        cx.background_executor().spawn(async move {
            let read = IslandRead::new(ticket, &kept, &desk);
            drop(events.unbounded_send(Event::IslandRead(Box::new(read))));
        }).detach();
    }

    pub(in crate::app) fn quiet_finished(&self, on: bool, cx: &mut AsyncApp) {
        let Some(result) = self.quiet.0.borrow_mut().take_result(on) else { return };
        if let Err(error) = result && !self.leaving.get() {
            log::warn!("game mode was not saved: {error:?}");
            self.quiet_warning(on, error, cx);
        }
        cx.update(|cx| self.settings.reload(cx));
    }
}

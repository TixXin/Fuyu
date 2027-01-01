mod installed;
mod resume;
mod rows;

pub(super) use rows::Load;

use std::{collections::HashMap, sync::{Arc, Weak}};

use app_kernel::{Kernel, PluginRecord, PluginState, Status};
use app_shell_ui::board::Piece;
use futures::{FutureExt, channel::oneshot, select_biased};
use fuyu_api::{Frame, Point, WidgetContext};
use fuyu_view::{Node, Rows};
use gpui::{App, EntityId};

use super::{bridge::{At, Bridge, Msg}, failed::Issue, placed::decode, recovery::Recording};

struct Flight {
    active: u64,
    owner: Arc<PluginState>,
    _stop: oneshot::Sender<()>,
    pending: Option<Queued>,
    cancelled: bool,
    manual: bool,
    installing: Option<Arc<()>>,
}

impl Flight {
    fn latest_owner(&self) -> Option<&PluginState> {
        if let Some(next) = &self.pending {
            Some(&next.owner)
        } else {
            (!self.cancelled).then_some(&self.owner)
        }
    }
}

struct Queued {
    owner: Arc<PluginState>,
    request: Request,
    manual: bool,
}

fn installed(kernel: &Kernel, at: &At) -> Option<PluginState> {
    let PluginRecord::Installed(state) = kernel.plugin_states().remove(&*at.plugin)? else { return None };
    (state.saved_on() && !state.paused && !state.runtime_blocked).then_some(state)
}

pub(super) fn matching_install(kernel: &Kernel, at: &At, owner: &PluginState) -> Option<PluginState> {
    installed(kernel, at).filter(|now| owner.same_package(now) == Some(true))
}

pub(super) struct Request {
    pub frame: Frame,
    pub widget: Option<(Piece, Box<WidgetContext>)>,
    pub escaped: u64,
    pub retry: bool,
}

#[derive(Default)]
pub(super) struct Refresh {
    clock: u64,
    flights: HashMap<At, Flight>,
    versions: HashMap<At, rows::Versions>,
    shown: HashMap<At, installed::Shown>,
    resume: resume::Resume,
}

pub(super) struct Range {
    pub source: EntityId,
    pub version: u64,
    pub list: String,
    pub from: u32,
    pub to: u32,
}

impl Range {
    pub fn accepts(&self, source: EntityId, version: u64, rows: &Rows) -> bool {
        self.source == source && self.version == version && self.from == rows.from && self.to > self.from
            && rows.rows.len() <= (self.to - self.from) as usize
    }
}

impl Refresh {
    pub(super) fn loading(&self, at: &At) -> bool {
        self.flights.get(at).and_then(Flight::latest_owner).is_some()
    }

    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    pub fn change(&mut self, at: &At, list: Option<&str>) {
        let next = self.tick();
        self.versions.entry(at.clone()).or_default().change(list, next);
    }

    pub fn version(&self, at: &At, list: &str) -> u64 {
        self.versions.get(at).map_or(0, |versions| versions.version(list))
    }

    pub fn cancel(&mut self, at: &At) {
        self.resume.cancel(at);
        if at.surface.point == Point::Tray {
            self.flights.remove(at);
        } else if let Some(flight) = self.flights.get_mut(at) {
            flight.pending = None;
            flight.installing = None;
            flight.cancelled = true;
        }
        self.versions.remove(at);
    }

    pub fn forget(&mut self, at: &At) {
        self.shown.remove(at);
    }

    pub fn stop(&mut self, plugin: &str) {
        self.resume.stop(plugin);
        self.flights.retain(|at, _| &*at.plugin != plugin);
        self.versions.retain(|at, _| &*at.plugin != plugin);
        self.shown.retain(|at, _| &*at.plugin != plugin);
    }

    fn schedule(&mut self, at: &At, job: Queued) -> Option<(u64, Queued, oneshot::Receiver<()>)> {
        if job.manual && self.flights.get(at).is_some_and(|flight| {
            flight.manual && !flight.cancelled && flight.owner.same_package(&job.owner) == Some(true)
                || flight.pending.as_ref().is_some_and(|next| next.manual && next.owner.same_package(&job.owner) == Some(true))
        }) {
            return None;
        }
        self.change(at, None);
        if let Some(flight) = self.flights.get_mut(at) {
            flight.pending = Some(job);
            flight.installing = None;
            return None;
        }
        let active = self.tick();
        let (stop, stopped) = oneshot::channel();
        self.flights.insert(at.clone(), Flight {
            active, owner: job.owner.clone(), _stop: stop, pending: None,
            cancelled: false, manual: job.manual, installing: None,
        });
        Some((active, job, stopped))
    }

    pub(super) fn current(&self, at: &At, serial: u64) -> Option<&Arc<PluginState>> {
        let flight = self.flights.get(at)?;
        (flight.active == serial && !flight.cancelled && flight.pending.is_none()).then_some(&flight.owner)
    }

    pub(super) fn reserve(&mut self, at: &At, serial: u64) -> Option<(bool, Weak<()>)> {
        self.current(at, serial)?;
        let flight = self.flights.get_mut(at)?;
        let alive = Arc::downgrade(flight.installing.insert(Arc::new(())));
        Some((flight.manual, alive))
    }

    fn finish(&mut self, at: &At, serial: u64) -> Option<Flight> {
        if self.flights.get(at)?.active != serial {
            return None;
        }
        self.flights.remove(at)
    }
}

async fn while_running<T>(stopped: &mut oneshot::Receiver<()>, work: impl Future<Output = T>) -> Option<T> {
    select_biased! {
        _ = stopped.fuse() => None,
        result = work.fuse() => Some(result),
    }
}

impl Queued {
    fn capture(kernel: &Kernel, at: &At, request: Request, manual: bool) -> Option<Self> {
        let owner = installed(kernel, at)?;
        owner.same_package(&owner)?;
        Some(Self { owner: Arc::new(owner), request, manual })
    }

    async fn draw(
        &self, at: &At, kernel: &Kernel, first: Option<Recording>, mut stopped: oneshot::Receiver<()>,
    ) -> Option<Result<Box<Node>, Issue>> {
        if let Some(recording) = first {
            let check = while_running(&mut stopped, recording.check(at, self.manual)).await?;
            if recording.closed() { return None; }
            if let Err(issue) = check { return Some(Err(issue)); }
        }
        let render = async {
            let frame = self.request.frame;
            match &self.request.widget {
                Some((_, widget)) => kernel.render_widget_for(&at.plugin, &self.owner, at.surface.clone(), frame, widget.clone()).await,
                None => kernel.render_for(&at.plugin, &self.owner, at.surface.clone(), frame).await,
            }
        };
        let answer = while_running(&mut stopped, render).await?;
        Some(match answer {
            Ok(bytes) => decode::<Node>(&bytes).map(Box::new).map_err(|error| {
                if matching_install(kernel, at, &self.owner).is_some() {
                    log::warn!("plugins: {} returned an invalid view: {error}", at.name());
                }
                Issue::Invalid
            }),
            Err(error) => {
                if matching_install(kernel, at, &self.owner).is_some() {
                    log::warn!("plugins: {} could not load: {}", at.name(), error.message);
                }
                Err(Issue::Unavailable)
            }
        })
    }
}

impl Bridge {
    pub(super) fn request(&self, at: At, request: Request, cx: &mut App) {
        self.request_from(at, request, false, cx);
    }

    pub(super) fn request_from(&self, at: At, request: Request, manual: bool, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        if self.recovery.closed() { return; }
        let Some(job) = Queued::capture(&kernel, &at, request, manual) else { return };
        self.request_draw(kernel, at, job, cx);
    }

    pub(super) fn retry_page(&self, at: At, expected: &PluginState, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        let Some(owner) = matching_install(&kernel, &at, expected) else { return };
        if owner.since != expected.since || owner.update_pending
            || !matches!(owner.status, Some(Status::Running | Status::Idle | Status::Starting))
        {
            return;
        }
        let request = match at.surface.point {
            Point::Window => self.page_request(&at, cx),
            Point::Widget => self.retry_piece(&at, cx),
            _ => None,
        };
        if let Some(request) = request {
            self.request_draw(kernel, at, Queued { owner: Arc::new(owner), request, manual: false }, cx);
        }
    }

    fn request_draw(&self, kernel: Arc<Kernel>, at: At, job: Queued, cx: &mut App) {
        if job.request.widget.is_some() && self.refresh.borrow_mut().defer_redraw(&at, &job.owner) {
            return;
        }
        self.schedule_draw(kernel, at, job, cx);
    }

    fn schedule_draw(&self, kernel: Arc<Kernel>, at: At, job: Queued, cx: &mut App) {
        if at.surface.point == Point::Tray && !self.tray_accepts(&at, &job.owner, cx) {
            return;
        }
        let Some((serial, job, stopped)) = self.refresh.borrow_mut().schedule(&at, job) else { return };
        let first = self.first_install(&at);
        let inbox = self.inbox.clone();
        cx.background_executor().spawn(async move {
            let Some(tree) = job.draw(&at, &kernel, first, stopped).await else { return };
            drop(inbox.unbounded_send(Msg::Drawn { at, serial, request: Box::new(job.request), tree }));
        })
        .detach();
    }

    pub(super) fn finish_request(&self, at: &At, serial: u64, cx: &mut App) -> Option<(bool, Arc<PluginState>)> {
        let flight = self.refresh.borrow_mut().finish(at, serial)?;
        if self.recovery.closed() || at.surface.point == Point::IslandPage && !self.active(at) {
            return None;
        }
        let kernel = self.kernel()?;
        if let Some(latest) = flight.pending {
            if matching_install(&kernel, at, &latest.owner).is_some() {
                self.schedule_draw(kernel, at.clone(), latest, cx);
            }
            return None;
        }
        if flight.cancelled { return None; }
        let current = matching_install(&kernel, at, &flight.owner)?;
        if at.surface.point == Point::Tray && (flight.owner.since != current.since || !self.tray_accepts(at, &current, cx)) {
            return None;
        }
        Some((flight.manual, flight.owner))
    }

    pub(super) fn completed(
        &self, at: &At, serial: u64, mut request: Request, retryable: bool, cx: &mut App,
    ) -> Option<(Request, Arc<PluginState>)> {
        let (manual, owner) = self.finish_request(at, serial, cx)?;
        if !retryable || request.retry || manual {
            return Some((request, owner));
        }
        request.retry = true;
        self.schedule_draw(self.kernel()?, at.clone(), Queued { owner, request, manual }, cx);
        None
    }

    pub(super) fn measured(&self, at: &At, room: (u32, u32), cx: &mut App) {
        if room.0 == 0 || room.1 == 0 {
            return;
        }
        let old = self.rooms.borrow_mut().insert(at.clone(), room);
        if old != Some(room) && self.shown.borrow().contains(at) {
            self.render(at.clone(), cx);
        }
    }
}

#[cfg(test)]
mod tests {
    mod lifecycle;

    use app_render::Page;
    use fuyu_api::Point;
    use gpui::{AppContext, TestAppContext};

    use super::*;

    fn page() -> At {
        At::new("one", Point::IslandPage, "main")
    }

    fn request(width: u32) -> Request {
        Request { frame: Frame::new(width, 300, false), widget: None, escaped: 0, retry: false }
    }

    #[gpui::test]
    fn rows_must_match_the_range_the_search_and_the_page_that_asked(cx: &mut TestAppContext) {
        let first = cx.new(|_| Page::new(|_| {}));
        let second = cx.new(|_| Page::new(|_| {}));
        let mut refresh = Refresh::default();
        refresh.change(&page(), None);
        let version = refresh.version(&page(), "results");
        let source = first.entity_id();
        let range = Range { source, version, list: "results".into(), from: 4, to: 5 };
        let mut rows = Rows::new().with_from(4).with_rows(vec![fuyu_view::row_item("a", "A")]);
        assert!(range.accepts(source, version, &rows));
        assert!(!range.accepts(second.entity_id(), version, &rows));
        refresh.change(&page(), Some("results"));
        assert!(!range.accepts(source, refresh.version(&page(), "results"), &rows));
        rows.from = 3;
        assert!(!range.accepts(source, version, &rows));
        rows.from = 4;
        rows.rows.push(fuyu_view::row_item("b", "B"));
        assert!(!range.accepts(source, version, &rows));
    }

    #[gpui::test]
    fn moving_a_page_to_a_new_drawer_discards_window_bound_controls(cx: &mut TestAppContext) {
        let (bridge, _) = Bridge::new(false);
        let old = cx.add_window(|_, _| Page::new(|_| {}));
        let new = cx.add_window(|_, _| Page::new(|_| {}));
        cx.update(|cx| {
            bridge.bind_window(&page(), old.into(), cx);
            bridge.views.borrow_mut().insert(page(), cx.new(|_| Page::new(|_| {})));
            bridge.bind_window(&page(), old.into(), cx);
            assert!(bridge.element(&page()).is_some());
            bridge.bind_window(&page(), new.into(), cx);
            assert!(bridge.element(&page()).is_none());
        });
    }
}

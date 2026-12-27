use std::{collections::HashMap, sync::{Arc, Weak}};

use app_kernel::Kernel;
use app_shell_ui::board::Piece;
use futures::{FutureExt, channel::oneshot, select_biased};
use fuyu_api::{Frame, Point, WidgetContext};
use fuyu_view::{Node, Rows};
use gpui::{App, EntityId};

use super::{bridge::{At, Bridge, Msg}, failed::Issue, placed::decode, recovery::Recording};

#[derive(Default)]
struct Flight {
    active: u64,
    stop: Option<oneshot::Sender<()>>,
    pending: Option<Request>,
    cancelled: bool,
    manual: bool,
    pending_manual: bool,
    installing: Option<Arc<()>>,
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
    versions: HashMap<At, (u64, HashMap<String, u64>)>,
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
        self.flights.get(at).is_some_and(|flight| !flight.cancelled || flight.pending.is_some())
    }

    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    pub fn change(&mut self, at: &At, list: Option<&str>) {
        let next = self.tick();
        let (page, lists) = self.versions.entry(at.clone()).or_default();
        if let Some(list) = list {
            lists.insert(list.to_owned(), next);
        } else {
            *page = next;
            lists.clear();
        }
    }

    pub fn version(&self, at: &At, list: &str) -> u64 {
        self.versions.get(at).map_or(0, |(page, lists)| lists.get(list).copied().unwrap_or(*page))
    }

    pub fn cancel(&mut self, at: &At) {
        if let Some(flight) = self.flights.get_mut(at) {
            flight.pending = None;
            flight.pending_manual = false;
            flight.installing = None;
            flight.cancelled = true;
        }
        self.versions.remove(at);
    }

    pub fn stop(&mut self, plugin: &str) {
        self.flights.retain(|at, _| &*at.plugin != plugin);
        self.versions.retain(|at, _| &*at.plugin != plugin);
    }

    fn start(&mut self, at: &At, request: Request) -> Option<(u64, Request)> {
        self.change(at, None);
        if let Some(flight) = self.flights.get_mut(at) {
            flight.pending = Some(request);
            flight.installing = None;
            return None;
        }
        let active = self.tick();
        self.flights.insert(at.clone(), Flight { active, ..Flight::default() });
        Some((active, request))
    }

    fn schedule(&mut self, at: &At, request: Request, manual: bool) -> Option<(u64, Request, oneshot::Receiver<()>)> {
        if manual && self.flights.get(at).is_some_and(|flight| {
            flight.pending_manual || flight.manual && !flight.cancelled
        }) {
            return None;
        }
        let started = self.start(at, request);
        let flight = self.flights.get_mut(at)?;
        let Some((serial, request)) = started else {
            flight.pending_manual = manual;
            return None;
        };
        let (stop, stopped) = oneshot::channel();
        flight.stop = Some(stop);
        flight.manual = manual;
        Some((serial, request, stopped))
    }

    pub(super) fn current(&self, at: &At, serial: u64) -> bool {
        self.flights.get(at).is_some_and(|flight| {
            flight.active == serial && !flight.cancelled && flight.pending.is_none()
        })
    }

    pub(super) fn reserve(&mut self, at: &At) -> Option<(bool, Weak<()>)> {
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

impl Request {
    async fn draw(
        &self, at: &At, kernel: &Kernel, first: Option<Recording>, manual: bool, mut stopped: oneshot::Receiver<()>,
    ) -> Option<Result<Box<Node>, Issue>> {
        if let Some(recording) = first {
            let check = while_running(&mut stopped, recording.check(at, manual)).await?;
            if recording.closed() { return None; }
            if let Err(issue) = check { return Some(Err(issue)); }
        }
        let render = async {
            match &self.widget {
                Some((_, widget)) => kernel.render_widget(&at.plugin, at.surface.clone(), self.frame, widget.clone()).await,
                None => kernel.render(&at.plugin, at.surface.clone(), self.frame).await,
            }
        };
        let answer = while_running(&mut stopped, render).await?;
        Some(match answer {
            Ok(bytes) => decode::<Node>(&bytes).map(Box::new).map_err(|error| {
                log::warn!("plugins: {} returned an invalid view: {error}", at.name());
                Issue::Invalid
            }),
            Err(error) => {
                log::warn!("plugins: {} could not load: {}", at.name(), error.message);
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
        let Some((serial, request, stopped)) = self.refresh.borrow_mut().schedule(&at, request, manual) else { return };
        let first = self.first_install(&at);
        let inbox = self.inbox.clone();
        cx.background_executor().spawn(async move {
            let Some(tree) = request.draw(&at, &kernel, first, manual, stopped).await else { return };
            drop(inbox.unbounded_send(Msg::Drawn { at, serial, request: Box::new(request), tree }));
        })
        .detach();
    }

    pub(super) fn finish_request(&self, at: &At, serial: u64, cx: &mut App) -> Option<bool> {
        let flight = self.refresh.borrow_mut().finish(at, serial)?;
        if self.recovery.closed() || at.surface.point == Point::IslandPage && !self.active(at) {
            return None;
        }
        if let Some(latest) = flight.pending {
            self.request_from(at.clone(), latest, flight.pending_manual, cx);
            return None;
        }
        (!flight.cancelled).then_some(flight.manual)
    }

    pub(super) fn completed(&self, at: &At, serial: u64, mut request: Request, retryable: bool, cx: &mut App) -> Option<Request> {
        let manual = self.finish_request(at, serial, cx)?;
        if !retryable || request.retry || manual {
            self.refresh.borrow_mut().change(at, None);
            return Some(request);
        }
        request.retry = true;
        self.request(at.clone(), request, cx);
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

    #[test]
    fn a_burst_only_paints_the_latest_layout_after_the_current_request() {
        let mut refresh = Refresh::default();
        let (serial, _) = refresh.start(&page(), request(300)).unwrap();
        for width in 301..=800 {
            assert!(refresh.start(&page(), request(width)).is_none());
        }
        let last = refresh.finish(&page(), serial).unwrap().pending.unwrap();
        assert_eq!(last.frame.width, 800);
        let (next, _) = refresh.start(&page(), last).unwrap();
        assert!(refresh.finish(&page(), next).unwrap().pending.is_none());
    }

    #[test]
    fn closing_and_reopening_the_same_size_cannot_accept_the_old_paint() {
        let mut refresh = Refresh::default();
        let (serial, _) = refresh.start(&page(), request(500)).unwrap();
        refresh.cancel(&page());
        assert!(refresh.start(&page(), request(500)).is_none());
        let stale = refresh.finish(&page(), serial).unwrap();
        assert!(stale.cancelled);
        let (next, _) = refresh.start(&page(), stale.pending.unwrap()).unwrap();
        assert!(refresh.finish(&page(), serial).is_none());
        assert!(!refresh.finish(&page(), next).unwrap().cancelled);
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

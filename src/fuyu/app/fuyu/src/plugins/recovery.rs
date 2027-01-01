use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::{HashMap, VecDeque},
    sync::{Arc, Weak},
};

use app_kernel::{Kernel, PluginState, Status};
use fuyu_api::{Point, Surface};
use fuyu_view::Node;
use futures::{StreamExt, channel::{mpsc::{UnboundedSender, unbounded}, oneshot}};
use gpui::{App, EntityId, Task, Window};

use super::{bridge::{At, Bridge, Msg}, failed::Issue, refresh::matching_install};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    Interrupted,
    Invalid,
    Read,
    Write,
}

impl From<Problem> for Issue {
    fn from(problem: Problem) -> Self {
        match problem {
            Problem::Interrupted => Self::Interrupted,
            Problem::Invalid => Self::Paused,
            Problem::Read => Self::Read,
            Problem::Write => Self::Write,
        }
    }
}

pub(crate) trait Recorder: Send + 'static {
    fn check(&mut self, plugin: &str, surface: &Surface, manual: bool) -> Result<(), Problem>;
    fn begin(&mut self, plugin: &str, surface: &Surface, manual: bool) -> Result<(), Problem>;
    fn end(&mut self, plugin: &str, surface: &Surface, installed: bool) -> Result<(), Problem>;
    fn clean(&mut self);
}

type Work = Box<dyn FnOnce(&mut dyn Recorder) + Send>;

#[derive(Clone)]
pub(crate) struct Recording(UnboundedSender<Work>);

impl Recording {
    pub(crate) fn start<R: Recorder>(open: impl FnOnce() -> R + Send + 'static, cx: &App) -> (Self, Task<()>) {
        let (send, mut work) = unbounded::<Work>();
        let done = cx.background_executor().spawn(async move {
            let mut recorder = open();
            while let Some(step) = work.next().await {
                step(&mut recorder);
            }
            recorder.clean();
        });
        (Self(send), done)
    }

    pub(crate) fn stop(&self) {
        self.0.close_channel();
    }

    pub(super) fn closed(&self) -> bool {
        self.0.is_closed()
    }

    async fn call<T: Send + 'static>(&self, step: impl FnOnce(&mut dyn Recorder) -> T + Send + 'static) -> Option<T> {
        let (send, result) = oneshot::channel();
        self.0.unbounded_send(Box::new(move |recorder| drop(send.send(step(recorder))))).ok()?;
        result.await.ok()
    }

    pub(super) async fn check(&self, at: &At, manual: bool) -> Result<(), Issue> {
        let at = at.clone();
        self.call(move |recorder| recorder.check(&at.plugin, &at.surface, manual))
            .await.unwrap_or(Err(Problem::Read)).map_err(Into::into)
    }

    fn begin(&self, paint: Paint, manual: bool, alive: Weak<()>, kernel: Arc<Kernel>, inbox: UnboundedSender<Msg>) {
        let recording = self.clone();
        drop(self.0.unbounded_send(Box::new(move |recorder| {
            if recording.closed() { return; }
            let at = &paint.ticket.at;
            let status = matching_install(&kernel, at, &paint.ticket.owner).and_then(|state| state.status);
            if !matches!(status, Some(Status::Running | Status::Starting | Status::Idle))
                || alive.upgrade().is_none() || recording.closed()
            {
                drop(inbox.unbounded_send(Msg::Recovery(Reply::Skipped(paint.ticket))));
                return;
            }
            let result = recorder.begin(&at.plugin, &at.surface, manual);
            drop(inbox.unbounded_send(Msg::Recovery(Reply::Began(paint, result))));
        })));
    }

    fn end(&self, ticket: Ticket, installed: Option<EntityId>, inbox: UnboundedSender<Msg>) {
        drop(self.0.unbounded_send(Box::new(move |recorder| {
            let at = &ticket.at;
            let result = recorder.end(&at.plugin, &at.surface, installed.is_some());
            drop(inbox.unbounded_send(Msg::Recovery(Reply::Ended(ticket, installed, result))));
        })));
    }
}

#[derive(Clone)]
pub(super) struct Ticket {
    at: At,
    serial: u64,
    owner: Arc<PluginState>,
    source: Option<EntityId>,
}

struct Installed {
    source: EntityId,
    serial: u64,
    owner: Arc<PluginState>,
}

pub(super) struct Paint {
    ticket: Ticket,
    escaped: u64,
    tree: Box<Node>,
}

pub(super) enum Reply {
    Skipped(Ticket),
    Began(Paint, Result<(), Problem>),
    Ended(Ticket, Option<EntityId>, Result<(), Problem>),
}

#[derive(Default)]
pub(super) struct Recovery {
    recording: OnceCell<Recording>,
    installed: RefCell<HashMap<At, Installed>>,
    waiting: RefCell<VecDeque<Paint>>,
    busy: Cell<Option<u64>>,
}

impl Recovery {
    pub(super) fn closed(&self) -> bool {
        self.recording.get().is_some_and(Recording::closed)
    }

    pub(super) fn forget(&self, plugin: &str) {
        self.installed.borrow_mut().retain(|at, _| &*at.plugin != plugin);
        self.waiting.borrow_mut().retain(|paint| &*paint.ticket.at.plugin != plugin);
    }
}

impl Bridge {
    pub(crate) async fn protect(&self, recording: Recording) {
        recording.call(|_| ()).await;
        _ = self.recovery.recording.set(recording);
    }

    pub(crate) fn stop_recording(&self) {
        if let Some(recording) = self.recovery.recording.get() {
            recording.stop();
        }
        self.recovery.waiting.borrow_mut().clear();
        self.escapes.take();
    }

    pub(super) fn first_install(&self, at: &At) -> Option<Recording> {
        if at.surface.point != Point::IslandPage { return None; }
        let recording = self.recovery.recording.get()?;
        if let Some(page) = self.element(at)
            && let Some(installed) = self.recovery.installed.borrow().get(at)
            && installed.source == page.entity_id()
            && self.kernel().and_then(|kernel| matching_install(&kernel, at, &installed.owner)).is_some()
        {
            return None;
        }
        Some(recording.clone())
    }

    fn current_install(&self, ticket: &Ticket) -> bool {
        !self.recovery.closed() && self.active(&ticket.at)
            && self.refresh.borrow().current(&ticket.at, ticket.serial).is_some()
            && self.element(&ticket.at).map(|page| page.entity_id()) == ticket.source
            && self.kernel().and_then(|kernel| matching_install(&kernel, &ticket.at, &ticket.owner)).is_some()
    }

    fn can_install_in(&self, ticket: &Ticket, window: &Window) -> bool {
        self.owners.borrow().get(&ticket.at).is_none_or(|owner| *owner == window.window_handle())
            && self.current_install(ticket)
    }

    pub(super) fn queue_install(&self, at: At, serial: u64, escaped: u64, tree: Box<Node>, cx: &mut App) {
        let owner = self.refresh.borrow().current(&at, serial).cloned();
        let Some(owner) = owner else {
            self.finish_request(&at, serial, cx);
            return;
        };
        let source = self.element(&at).map(|page| page.entity_id());
        let ticket = Ticket { at, serial, owner, source };
        if !self.current_install(&ticket) {
            self.finish_request(&ticket.at, serial, cx);
            return;
        }
        self.recovery.waiting.borrow_mut().push_back(Paint { ticket, escaped, tree });
        self.next_install(cx);
    }

    fn next_install(&self, cx: &mut App) {
        if self.recovery.busy.get().is_some() { return; }
        while let Some(paint) = self.recovery.waiting.borrow_mut().pop_front() {
            let Ticket { at, serial, .. } = &paint.ticket;
            if self.current_install(&paint.ticket)
                && let Some(recording) = self.first_install(at)
                && let Some(kernel) = self.kernel()
                && let Some((manual, alive)) = self.refresh.borrow_mut().reserve(at, *serial)
            {
                self.recovery.busy.set(Some(*serial));
                recording.begin(paint, manual, alive, kernel, self.inbox.clone());
                return;
            }
            self.finish_request(at, *serial, cx);
        }
    }

    pub(super) fn undelivered(&self, msg: Msg, cx: &mut App) {
        match msg {
            Msg::Recovery(reply) => self.recovered(reply, None, cx),
            Msg::Drawn { at, serial, .. } => {
                self.finish_request(&at, serial, cx);
            }
            other => self.without_island(other, cx),
        }
    }

    pub(super) fn recovered(&self, reply: Reply, window: Option<&mut Window>, cx: &mut App) {
        let serial = match &reply {
            Reply::Skipped(ticket) | Reply::Began(Paint { ticket, .. }, _) | Reply::Ended(ticket, ..) => ticket.serial,
        };
        if self.recovery.busy.get() != Some(serial) { return; }
        let (ticket, problem) = match reply {
            Reply::Began(paint, Ok(())) => return self.install_reserved(paint, window, cx),
            Reply::Began(paint, Err(problem)) => (paint.ticket, Some(problem)),
            Reply::Ended(ticket, Some(source), Err(problem)) => {
                let mut pages = self.recovery.installed.borrow_mut();
                let ours = pages.get(&ticket.at).is_some_and(|page| page.serial == ticket.serial && page.source == source);
                if ours { pages.remove(&ticket.at); }
                (ticket, ours.then_some(problem))
            }
            Reply::Skipped(ticket) | Reply::Ended(ticket, ..) => (ticket, None),
        };
        let at = &ticket.at;
        if let (Some(issue), Some(window)) = (problem, window) {
            self.in_window(at, window, cx, |window, cx| {
                if !self.can_install_in(&ticket, window) { return; }
                let tree = self.failed_tree(at, issue.into());
                self.refresh.borrow_mut().change(at, None);
                self.install(at, tree, window, cx, |_| self.escape_forgotten(at));
            });
        }
        self.finish_request(at, ticket.serial, cx);
        self.recovery.busy.set(None);
        self.next_install(cx);
    }

    fn install_reserved(&self, paint: Paint, window: Option<&mut Window>, cx: &mut App) {
        let Paint { ticket, escaped, tree } = paint;
        let at = &ticket.at;
        let Some(recording) = self.recovery.recording.get() else { return };
        let mut installed = false;
        if let Some(window) = window {
            self.in_window(at, window, cx, |window, cx| {
                if !self.can_install_in(&ticket, window) { return; }
                self.failed.borrow_mut().remove(at);
                let escape = self.prepare_escape(at, &tree, window, escaped, &ticket.owner);
                self.install(at, *tree, window, cx, |source| {
                    self.refresh.borrow_mut().installed_rows(at, source, Some(ticket.owner.clone()));
                    self.install_escape(at, source, escape);
                    installed = true;
                    let page = Installed { source, serial: ticket.serial, owner: ticket.owner.clone() };
                    self.recovery.installed.borrow_mut().insert(at.clone(), page);
                    let done = Ticket { source: Some(source), ..ticket.clone() };
                    recording.end(done, Some(source), self.inbox.clone());
                });
            });
        }
        if !installed {
            recording.end(ticket, None, self.inbox.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    mod ownership;
    use std::{sync::{atomic::{AtomicUsize, Ordering}, mpsc}, time::{Duration, Instant}};
    use app_kernel::{News, Patience};
    use app_shell_core::{arbiter::desk::{Desk, Wishes}, settings::IslandSettings};
    use app_shell_ui::{Island, Room};
    use fuyu_api::Inbound;
    use gpui::TestAppContext;

    use super::*;
    use crate::offer::fake;

    struct Probe {
        inbox: UnboundedSender<Msg>,
        trace: mpsc::Sender<String>,
        drawing: Option<Surface>,
        paused: bool,
        replaced: bool,
        fail_write: bool,
    }

    impl Recorder for Probe {
        fn check(&mut self, _: &str, surface: &Surface, manual: bool) -> Result<(), Problem> {
            assert_eq!(surface.point, Point::IslandPage);
            if !manual && surface.id == "paused" && self.paused { return Err(Problem::Interrupted); }
            if !manual && surface.id == "invalid" { return Err(Problem::Invalid); }
            Ok(())
        }

        fn begin(&mut self, plugin: &str, surface: &Surface, manual: bool) -> Result<(), Problem> {
            self.check(plugin, surface, manual)?;
            if surface.id == "paused" && std::mem::take(&mut self.fail_write) { return Err(Problem::Write); }
            assert!(self.drawing.replace(surface.clone()).is_none());
            self.trace.send(format!("begin {}", surface.id)).unwrap();
            let message = match surface.id.as_str() {
                "hidden" => Msg::Seen { key: format!("{plugin}#hidden").into(), seen: false },
                "stopped" => Msg::News(News::Status { plugin: plugin.into(), status: Status::NotNeeded }),
                "newer" if !self.replaced => {
                    self.replaced = true;
                    Msg::News(News::Changed { plugin: plugin.into(), surface: surface.clone(), list: None })
                }
                _ => return Ok(()),
            };
            assert!(self.inbox.unbounded_send(message).is_ok());
            Ok(())
        }

        fn end(&mut self, _: &str, surface: &Surface, installed: bool) -> Result<(), Problem> {
            assert_eq!(self.drawing.take().as_ref(), Some(surface));
            if surface.id == "paused" && installed { self.paused = false; }
            let outcome = if installed { "set" } else { "cancel" };
            self.trace.send(format!("{outcome} {}", surface.id)).unwrap();
            if surface.id == "finish" && std::mem::take(&mut self.fail_write) { return Err(Problem::Write); }
            Ok(())
        }
        fn clean(&mut self) { self.trace.send("clean".into()).unwrap(); }
    }

    fn settle(bridge: &Bridge, pages: &[&At], cx: &mut TestAppContext) {
        let start = Instant::now();
        loop {
            cx.run_until_parked();
            if bridge.recovery.busy.get().is_none() && pages.iter().all(|at| !bridge.refresh.borrow().loading(at)) { break; }
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::yield_now();
        }
    }

    #[gpui::test]
    async fn only_current_first_trees_reach_the_recorder_and_retry_is_for_one_request(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let pairs = [("@a/first", "node", ["one", "paused"]), ("@a/second", "rust", ["two", "hidden"]), ("@a/last", "rust", ["newer", "stopped"])];
        let world = runtime.block_on(async {
            let world = fake::World::new();
            world.fakes.script("pages", move || {
                let count = count.clone();
                fake::plain(&[], move |message, out| {
                    if let Inbound::Render { id, surface, frame } = message && frame.width == 480 && surface.id == "paused"
                        && count.fetch_add(1, Ordering::SeqCst) == 0
                    {
                        out.said.clear();
                        out.done(*id, serde_json::Value::Null);
                    }
                    Ok(())
                })
            });
            world.fakes.node.store(true, Ordering::SeqCst);
            for (plugin, runtime, pages) in pairs {
                let points = pages.map(|id| format!(r#"{{kind="island.page/v2", id="{id}", title={{zh="页", en="Page"}}}}"#));
                let manifest = format!("runtime = \"{runtime}\"\npoints = [{}]", points.join(","));
                let folder = world.package(plugin, "1.0.0", "pages", &manifest);
                if runtime == "node" { std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap(); }
                world.kernel.install(folder, false, Patience::User).await.unwrap();
                world.up(plugin).await;
            }
            world
        });
        let (bridge, _) = Bridge::new(true);
        let (trace, log) = mpsc::channel();
        let probe = Probe { inbox: bridge.inbox.clone(), trace, drawing: None, paused: true, replaced: false, fail_write: true };
        let (recording, drained) = cx.update(|cx| Recording::start(move || probe, cx));
        bridge.protect(recording).await;
        bridge.kernel.replace(Some(world.kernel.clone()));
        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let host = bridge.clone();
        let island = cx.add_window(move |_, _| Island::new(host, IslandSettings::default(), Desk::new(Wishes::default(), []), Room { width: 900.0, height: 700.0 }));
        cx.update(|cx| bridge.feed(island, cx));
        let [[one, paused], [two, hidden], [newer, stopped]] = pairs.map(|(plugin, _, ids)| ids.map(|id| At::new(plugin, Point::IslandPage, id)));
        let show = |pages: &[&At], cx: &mut TestAppContext| {
            cx.update(|cx| for at in pages {
                bridge.rooms.borrow_mut().insert((*at).clone(), (480, 300));
                bridge.surface_seen(at, true, cx);
            });
            settle(&bridge, pages, cx);
        };
        let events = || log.try_iter().collect::<Vec<_>>().join(",");
        show(&[&one, &two, &paused], cx);
        assert!(matches!(events().as_str(), "begin one,set one,begin two,set two" | "begin two,set two,begin one,set one"));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(bridge.failed.borrow().contains(&paused));
        let retry = |cx: &mut TestAppContext| {
            assert!(bridge.retry_failed(&paused, &fuyu_view::Action::of(&"retry-view")));
            settle(&bridge, &[&paused], cx);
        };
        retry(cx);
        show(&[&one, &paused], cx);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(events().is_empty());
        retry(cx);
        assert!(bridge.failed.borrow().contains(&paused) && events().is_empty());
        retry(cx);
        assert!(!bridge.failed.borrow().contains(&paused));
        assert_eq!(events(), "begin paused,set paused");
        show(&[&hidden], cx);
        assert_eq!(events(), "begin hidden,cancel hidden");
        show(&[&newer], cx);
        assert!(bridge.element(&hidden).is_none() && bridge.element(&newer).is_some());
        assert_eq!(events(), "begin newer,cancel newer,begin newer,set newer");
        show(&[&stopped], cx);
        assert!(bridge.element(&stopped).is_none());
        bridge.stop_recording();
        drained.await;
        assert_eq!(events(), "begin stopped,cancel stopped,clean");
        runtime.block_on(world.kernel.close());
    }
}

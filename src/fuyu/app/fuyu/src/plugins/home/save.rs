use std::{mem, sync::Arc, time::UNIX_EPOCH};

use app_kernel::Preferences;
use app_kit::Tone;
use app_shell_core::{
    arbiter::{attention::Cause, banner::Banner, desk::Reply},
    board::layout::Layout,
};
use app_shell_ui::{Island, Notice};
use futures::{
    StreamExt,
    channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded},
};
use gpui::{App, Context, EntityId, Task, Window};

use super::{Bridge, Msg};

const HOST: &str = "fuyu";
const UNSAVED: &str = "home-layout-unsaved";
const GLANCE_UNSAVED: &str = "glance-layout-unsaved";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ticket {
    owner: EntityId,
    serial: u64,
}

struct Write {
    ticket: Ticket,
    layout: Arc<Layout>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    Closed,
    Write,
}

#[derive(Clone, Copy, Debug)]
pub(in super::super) struct Report {
    ticket: Ticket,
    result: Result<(), Failure>,
}

impl Report {
    fn send(self, inbox: &UnboundedSender<Msg>) -> bool {
        if let Err(failure) = self.result {
            log::warn!("plugins: home layout {} was not saved: {failure:?}", self.ticket.serial);
        }
        if inbox.unbounded_send(Msg::HomeSaveResult(self)).is_err() {
            log::debug!("plugins: the home host closed before the save result arrived");
            return false;
        }
        true
    }
}

enum Worker {
    Loading(UnboundedReceiver<Write>),
    Running { store: Preferences, task: Task<()> },
    Stopped,
}

pub(super) struct State {
    part: &'static str,
    current: Ticket,
    pending: Option<Arc<Layout>>,
    failed: Option<Failure>,
    warned: bool,
    send: UnboundedSender<Write>,
    worker: Worker,
}

impl State {
    pub(super) fn new(owner: EntityId, part: &'static str) -> Self {
        let (send, receive) = unbounded();
        Self {
            part,
            current: Ticket { owner, serial: 0 },
            pending: None,
            failed: None,
            warned: false,
            send,
            worker: Worker::Loading(receive),
        }
    }

    pub(super) fn ready(&self) -> bool {
        matches!(self.worker, Worker::Running { .. })
    }

    pub(super) fn start(&mut self, store: Preferences, bridge: &Bridge, cx: &mut App) {
        if !matches!(self.worker, Worker::Loading(_)) {
            return;
        }
        self.listen(store, &bridge.inbox, cx);
        let owner = self.current.owner;
        let bridge = bridge.me.clone();
        cx.on_app_quit(move |_| {
            let drain = bridge.upgrade().and_then(|bridge| {
                bridge.with_save(owner, Self::stop)?
            });
            async move {
                if let Some(task) = drain {
                    task.await;
                }
            }
        }).detach();
    }

    fn stop(&mut self) -> Option<Task<()>> {
        self.send.close_channel();
        match mem::replace(&mut self.worker, Worker::Stopped) {
            Worker::Running { task, .. } => Some(task),
            _ => None,
        }
    }

    fn listen(&mut self, store: Preferences, inbox: &UnboundedSender<Msg>, cx: &mut App) {
        let (mut receive, previous) = match mem::replace(&mut self.worker, Worker::Stopped) {
            Worker::Loading(receive) => (receive, None),
            Worker::Running { task, .. } => {
                let (send, receive) = unbounded();
                self.send = send;
                (receive, Some(task))
            }
            Worker::Stopped => return,
        };
        let kept = store.clone();
        let part = self.part;
        let inbox = inbox.clone();
        let task = cx.background_executor().spawn(async move {
            if let Some(previous) = previous {
                previous.await;
            }
            while let Some(Write { ticket, layout }) = receive.next().await {
                let result = kept.set(part, layout.as_ref()).map_err(|_| Failure::Write);
                Report { ticket, result }.send(&inbox);
            }
        });
        self.worker = Worker::Running { store, task };
    }

    pub(super) fn change(&mut self, layout: Layout, inbox: &UnboundedSender<Msg>, cx: &mut App) {
        self.submit(Arc::new(layout), inbox, cx);
    }

    pub(super) fn retry(&mut self, inbox: &UnboundedSender<Msg>, cx: &mut App) {
        if self.failed.is_some() && let Some(layout) = &self.pending {
            self.submit(Arc::clone(layout), inbox, cx);
        }
    }

    fn submit(&mut self, layout: Arc<Layout>, inbox: &UnboundedSender<Msg>, cx: &mut App) {
        if matches!(self.worker, Worker::Stopped) {
            return;
        }
        self.current.serial += 1;
        self.pending = Some(Arc::clone(&layout));
        self.failed = None;
        let ticket = self.current;
        if self.send.unbounded_send(Write { ticket, layout }).is_err() {
            if let Worker::Running { store, .. } = &self.worker {
                self.listen(store.clone(), inbox, cx);
            }
            let report = Report { ticket, result: Err(Failure::Closed) };
            if !report.send(inbox) {
                self.receive(report);
            }
        }
    }

    fn receive(&mut self, report: Report) -> bool {
        if report.ticket != self.current || self.pending.is_none() || self.failed.is_some() || !self.ready() {
            return false;
        }
        self.failed = report.result.err();
        if self.failed.is_none() {
            self.pending = None;
            self.warned = false;
        }
        true
    }
}

fn notice(home: bool, chinese: bool, at: f64) -> Notice {
    let (title, body) = if !home && chinese {
        ("浮笺的改动尚未保存", "再调整一次可重试")
    } else if !home {
        ("Glance changes not saved", "Arrange it again to retry.")
    } else if chinese {
        ("首页组件的改动尚未保存", "重新打开首页可重试")
    } else {
        ("Home widget changes not saved", "Reopen Home to retry.")
    };
    let banner = Banner {
        plugin: HOST.to_owned(),
        id: if home { UNSAVED } else { GLANCE_UNSAVED }.to_owned(),
        cause: Cause::UserEvent { at },
        title: title.to_owned(),
        body: body.to_owned(),
        ..Banner::default()
    };
    Notice { banner, tone: Tone::Warn, ..Notice::default() }
}

impl Bridge {
    fn with_save<Done>(&self, owner: EntityId, work: impl FnOnce(&mut State) -> Done) -> Option<Done> {
        if let Some(home) = self.home.borrow_mut().as_mut().filter(|home| home.board.entity_id() == owner) {
            return Some(work(&mut home.save));
        }
        self.glance_save(owner).map(|mut save| work(&mut save))
    }

    #[cfg(test)]
    pub(crate) fn home_save_pending(&self) -> bool {
        self.home.borrow().as_ref().is_some_and(|home| home.save.pending.is_some())
    }

    #[cfg(test)]
    pub(crate) fn home_save_failed(&self) -> bool {
        self.home.borrow().as_ref().is_some_and(|home| home.save.failed.is_some())
    }

    pub(in super::super) fn home_save_result(&self, report: Report, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let owner = report.ticket.owner;
        let home = self.board().is_some_and(|board| board.entity_id() == owner);
        let found = self.with_save(owner, |save| {
            let warned = save.warned;
            save.receive(report).then(|| (warned, save.pending.is_some(), save.failed.is_some()))
        }).flatten();
        let Some((warned, pending, failed)) = found else { return };
        if !pending {
            if warned {
                island.withdraw(HOST, if home { UNSAVED } else { GLANCE_UNSAVED }, window, cx);
            }
            return;
        }
        if warned || island.is_hidden() || !failed {
            return;
        }
        let now = cx.background_executor().utc_now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let reply = island.notify_user(notice(home, self.chinese.get(), now.as_secs_f64() * 1000.0), window, cx);
        if matches!(reply, Reply::Shown | Reply::Queued { .. }) {
            self.with_save(owner, |save| save.warned |= save.current == report.ticket);
        }
    }
}

#[cfg(test)]
mod tests;

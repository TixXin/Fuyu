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

use super::{Bridge, Msg, PART};

const HOST: &str = "fuyu";
const UNSAVED: &str = "home-layout-unsaved";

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
    current: Ticket,
    pending: Option<Arc<Layout>>,
    failed: Option<Failure>,
    warned: bool,
    send: UnboundedSender<Write>,
    worker: Worker,
}

impl State {
    pub(super) fn new(owner: EntityId) -> Self {
        let (send, receive) = unbounded();
        Self {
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
                let mut home = bridge.home.borrow_mut();
                home.as_mut().filter(|home| home.board.entity_id() == owner)?.save.stop()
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
        let inbox = inbox.clone();
        let task = cx.background_executor().spawn(async move {
            if let Some(previous) = previous {
                previous.await;
            }
            while let Some(Write { ticket, layout }) = receive.next().await {
                let result = kept.set(PART, layout.as_ref()).map_err(|_| Failure::Write);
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

fn notice(chinese: bool, at: f64) -> Notice {
    let (title, body) = if chinese {
        ("首页组件的改动尚未保存", "重新打开首页可重试")
    } else {
        ("Home widget changes not saved", "Reopen Home to retry.")
    };
    let banner = Banner {
        plugin: HOST.to_owned(),
        id: UNSAVED.to_owned(),
        cause: Cause::UserEvent { at },
        title: title.to_owned(),
        body: body.to_owned(),
        ..Banner::default()
    };
    Notice { banner, tone: Tone::Warn, ..Notice::default() }
}

impl Bridge {
    pub(crate) fn home_save_pending(&self) -> bool {
        self.home.borrow().as_ref().is_some_and(|home| home.save.pending.is_some())
    }

    pub(crate) fn home_save_failed(&self) -> bool {
        self.home.borrow().as_ref().is_some_and(|home| home.save.failed.is_some())
    }

    pub(in super::super) fn home_save_result(&self, report: Report, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let warned = {
            let mut home = self.home.borrow_mut();
            let Some(home) = home.as_mut() else { return };
            let warned = home.save.warned;
            if !home.save.receive(report) {
                return;
            }
            warned
        };
        if !self.home_save_pending() {
            if warned {
                island.withdraw(HOST, UNSAVED, window, cx);
            }
            return;
        }
        if warned || island.is_hidden() || !self.home_save_failed() {
            return;
        }
        let now = cx.background_executor().utc_now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let reply = island.notify_user(notice(self.chinese.get(), now.as_secs_f64() * 1000.0), window, cx);
        if matches!(reply, Reply::Shown | Reply::Queued { .. })
            && let Some(home) = self.home.borrow_mut().as_mut()
            && home.save.current == report.ticket
        {
            home.save.warned = true;
        }
    }
}

#[cfg(test)]
mod tests;

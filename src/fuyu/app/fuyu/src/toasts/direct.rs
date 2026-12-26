use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Weak, atomic::Ordering, mpsc},
    time::{Duration, Instant},
};

use app_kernel::{Kernel, KernelRef};
use app_shell_core::arbiter::banner::{Banner, Button};
use app_shell_native::ToastTold;
use app_system_base::{events::{Events, Streams}, store::{self, Loaded}};
use futures::channel::{mpsc::UnboundedSender, oneshot};
use fuyu_api::{BoxFuture, Caller, DeliveryState, Failure};
use fuyu_contracts_plugins::notifications::{Acted, Delivery, Notifications, NotificationsV1, SERVICE, Show};

use super::{Event, Slips};

const PREFIX: &str = "direct ";
const WAIT: Duration = Duration::from_secs(5);
const LIMIT: usize = 50;

type Reply = oneshot::Sender<Result<Delivery, Failure>>;

enum Job {
    Show(String, Show, bool, Reply),
    Close(String, String, oneshot::Sender<()>),
    Shown(u64),
    Refused(u64),
    Pressed(u64, Option<String>),
    Listen(String),
    Unlisten(String),
    Received(u64),
    Release(String, mpsc::Sender<()>),
    Finish(mpsc::Sender<()>),
}

#[derive(Clone)]
pub(super) struct Mailbox(mpsc::Sender<Job>);

impl Mailbox {
    pub(super) fn heard(&self, told: &ToastTold) -> bool {
        let id = match told {
            ToastTold::Shown { id } | ToastTold::Refused { id } |
            ToastTold::NeverShown { id } | ToastTold::Pressed { id, .. } => id,
        };
        let Some(seq) = id.strip_prefix(PREFIX).and_then(|n| n.parse().ok()) else { return false };
        let job = match told {
            ToastTold::Shown { .. } => Job::Shown(seq),
            ToastTold::Pressed { action, .. } => Job::Pressed(seq, action.clone()),
            _ => Job::Refused(seq),
        };
        let _ = self.0.send(job);
        true
    }

    pub(super) fn finish(&self) {
        let (done, wait) = mpsc::channel();
        if self.0.send(Job::Finish(done)).is_ok() {
            let _ = wait.recv_timeout(WAIT);
        }
    }
}

struct Service {
    mailbox: Mailbox,
    events: UnboundedSender<Event>,
}

fn gone() -> Failure {
    Failure::new(Failure::NOT_READY, "notifications unavailable")
}

impl Notifications for Service {
    fn show(&self, caller: Caller, show: Show) -> BoxFuture<'_, Result<Delivery, Failure>> {
        Box::pin(async move {
            show.check()?;
            let plugin = caller.plugin().ok_or_else(gone)?.to_owned();
            let (ask, permit) = oneshot::channel();
            let allowed = self.events.unbounded_send(Event::MayNotify(plugin.clone(), ask)).is_ok()
                && tokio::time::timeout(WAIT, permit).await.is_ok_and(|v| v.unwrap_or(false));
            let (reply, wait) = oneshot::channel();
            self.mailbox.0.send(Job::Show(plugin, show, allowed, reply)).map_err(|_| gone())?;
            wait.await.map_err(|_| gone())?
        })
    }

    fn close(&self, caller: Caller, id: String) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let plugin = caller.plugin().ok_or_else(gone)?.to_owned();
            let (done, wait) = oneshot::channel();
            self.mailbox.0.send(Job::Close(plugin, id, done)).map_err(|_| gone())?;
            wait.await.map_err(|_| gone())
        })
    }
}

struct Active {
    plugin: String,
    show: Show,
    reply: Option<Reply>,
    by: Instant,
}

impl Active {
    fn answer(&mut self, revision: u64, state: DeliveryState) {
        if let Some(reply) = self.reply.take() {
            let _ = reply.send(Ok(Delivery { id: self.show.id.clone(), revision, state }));
        }
    }
}

struct Desk {
    kernel: KernelRef,
    slips: Weak<Slips>,
    active: HashMap<u64, Active>,
    next: u64,
    file: PathBuf,
    pending: Vec<(String, Acted)>,
    sent: HashSet<u64>,
    streams: Streams,
}

impl Slips {
    pub fn register(self: &Arc<Self>, kernel: &Kernel, file: PathBuf, events: UnboundedSender<Event>) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        let mailbox = Mailbox(tx);
        let streams = Streams::default();
        let mut pending = match store::load::<Vec<(String, Acted)>>(&file) {
            Loaded::Ready(all) | Loaded::Restored(all) => all,
            Loaded::Missing | Loaded::Damaged => Vec::new(),
            Loaded::Unreadable(error) => return Err(error.to_string()),
        };
        let disabled = kernel.disabled_plugins();
        let before = pending.len();
        pending.retain(|(owner, _)| !disabled.contains(owner));
        if before != pending.len() {
            store::save(&file, &pending).map_err(|error| error.to_string())?;
        }
        let next = pending.iter().map(|(_, action)| action.seq).max().unwrap_or_default()
            .max(app_system_base::clock::wall_ms().max(0) as u64 * 1000);
        let mut desk = Desk {
            kernel: kernel.downgrade(), slips: Arc::downgrade(self), active: HashMap::new(),
            next, file, pending, sent: HashSet::new(), streams: streams.clone(),
        };
        self.direct.set(mailbox.clone()).map_err(|_| "notifications already registered".to_owned())?;
        std::thread::Builder::new().name("notifications".into()).spawn(move || desk.run(rx))
            .map_err(|e| e.to_string())?;
        let release = mailbox.clone();
        let service = Arc::new(Service { mailbox: mailbox.clone(), events });
        kernel.system(SERVICE, move |plugin| {
            let (done, wait) = mpsc::channel();
            if release.0.send(Job::Release(plugin.to_owned(), done)).is_ok() {
                let _ = wait.recv_timeout(WAIT);
            }
        }, move |ctx| {
            ctx.provide::<NotificationsV1>(service)
                .own(NotificationsV1::acted(), move |caller, (), out| {
                    let owner = caller.plugin().unwrap_or_default().to_owned();
                    let ready = mailbox.clone();
                    let listen = Job::Listen(owner.clone());
                    let flow = streams.listen(&owner, SERVICE, "acted", out, move || {
                        let _ = ready.0.send(listen);
                    });
                    let leave = mailbox.clone();
                    Box::pin(async move {
                        let _guard = app_system_base::subscription::Subscription::new(move || {
                            let _ = leave.0.send(Job::Unlisten(owner));
                        });
                        flow.await
                    })
                })
                .by_user();
            Ok(())
        })
    }
}

impl Desk {
    fn save(&self) {
        if let Err(error) = store::save(&self.file, &self.pending) {
            log::warn!("notification actions could not be saved: {error}");
        }
    }

    fn deliver(&mut self, plugin: &str) {
        let Some(slips) = self.slips.upgrade() else { return };
        let Some(mailbox) = slips.direct.get() else { return };
        for (owner, action) in &self.pending {
            let seq = action.seq;
            if plugin != owner || self.sent.contains(&seq) {
                continue;
            }
            let tx = mailbox.0.clone();
            let done = Arc::new(move || { let _ = tx.send(Job::Received(seq)); });
            if let Ok(body) = serde_json::to_value(action)
                && self.streams.emit_confirmed(owner, SERVICE, "acted", body, done)
            {
                self.sent.insert(seq);
            }
        }
    }

    fn find(&self, plugin: &str, id: &str) -> Option<u64> {
        self.active.iter().find_map(|(&seq, one)| (one.plugin == plugin && one.show.id == id).then_some(seq))
    }

    fn close(&mut self, seq: u64) {
        let Some(mut active) = self.active.remove(&seq) else { return };
        if let Some(slips) = self.slips.upgrade() {
            slips.post.close(&format!("{PREFIX}{seq}"));
        }
        if let Some(kernel) = self.kernel.upgrade() {
            kernel.release_notification(&active.plugin, &active.show.id, seq);
        }
        active.answer(seq, DeliveryState::Unavailable);
    }

    fn show(&mut self, plugin: String, show: Show, allowed: bool, reply: Reply) {
        if reply.is_canceled() {
            return;
        }
        if let Some(seq) = self.find(&plugin, &show.id) {
            if !show.replace {
                let _ = reply.send(Err(Failure::new("conflict", "notification already exists")));
                return;
            }
            self.close(seq);
        }
        let Some(revision) = self.next.checked_add(1) else {
            let _ = reply.send(Err(gone()));
            return;
        };
        self.next = revision;
        let unavailable = |reply: Reply, id| {
            let _ = reply.send(Ok(Delivery { id, revision, state: DeliveryState::Unavailable }));
        };
        let Some(slips) = self.slips.upgrade() else { return unavailable(reply, show.id) };
        let Some(kernel) = self.kernel.upgrade() else { return unavailable(reply, show.id) };
        let Some(cover) = (slips.covered)() else { return unavailable(reply, show.id) };
        if !allowed || cover.locked || slips.over.load(Ordering::SeqCst)
            || self.active.values().filter(|one| one.plugin == plugin).count()
                + self.pending.iter().filter(|(owner, _)| *owner == plugin).count() >= LIMIT
            || !kernel.reserve_notification(&plugin, &show.id, revision)
        {
            return unavailable(reply, show.id);
        }
        let banner = Banner {
            plugin: plugin.clone(), id: show.id.clone(), title: show.title.clone(), body: show.body.clone(),
            buttons: show.actions.iter().map(|a| Button {
                action: a.action.clone(), label: a.label.clone(), ..Button::default()
            }).collect(),
            ..Banner::default()
        }.cleaned();
        let mut toast = slips.toast(&banner, cover);
        toast.id = format!("{PREFIX}{revision}");
        self.active.insert(revision, Active { plugin, show, reply: Some(reply), by: Instant::now() + WAIT });
        slips.draw();
        slips.post.show(toast);
    }

    fn press(&mut self, seq: u64, action: Option<String>) {
        let Some(active) = self.active.get_mut(&seq) else { return };
        if self.slips.upgrade().and_then(|slips| (slips.covered)()).is_none_or(|c| c.locked) {
            return;
        }
        if action.as_ref().is_some_and(|key| !active.show.actions.iter().any(|a| a.action == *key)) {
            return;
        }
        active.answer(seq, DeliveryState::Shown);
        let plugin = active.plugin.clone();
        let acted = Acted { id: active.show.id.clone(), action, seq };
        self.close(seq);
        self.pending.push((plugin.clone(), acted));
        self.save();
        self.deliver(&plugin);
    }

    fn release(&mut self, plugin: &str) {
        let held: Vec<_> = self.active.iter().filter(|(_, a)| a.plugin == plugin).map(|(&seq, _)| seq).collect();
        for seq in held {
            self.close(seq);
        }
        let before = self.pending.len();
        self.pending.retain(|(owner, action)| {
            if owner == plugin {
                self.sent.remove(&action.seq);
            }
            owner != plugin
        });
        if self.pending.len() != before {
            self.save();
        }
    }

    fn run(&mut self, rx: mpsc::Receiver<Job>) {
        loop {
            let waiting = self.active.values().filter(|a| a.reply.is_some()).map(|a| a.by).min();
            let job = match waiting {
                None => rx.recv().ok(),
                Some(by) => match rx.recv_timeout(by.saturating_duration_since(Instant::now())) {
                    Ok(job) => Some(job),
                    Err(mpsc::RecvTimeoutError::Disconnected) => None,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let late: Vec<_> = self.active.iter().filter(|(_, a)| a.by <= Instant::now() && a.reply.is_some())
                            .map(|(&seq, _)| seq).collect();
                        for seq in late {
                            self.close(seq);
                        }
                        continue;
                    }
                }
            };
            match job {
                Some(Job::Show(plugin, show, allowed, reply)) => self.show(plugin, show, allowed, reply),
                Some(Job::Close(plugin, id, done)) => {
                    if let Some(seq) = self.find(&plugin, &id) {
                        self.close(seq);
                    }
                    let _ = done.send(());
                }
                Some(Job::Shown(seq)) => {
                    if let Some(active) = self.active.get_mut(&seq) {
                        active.answer(seq, DeliveryState::Shown);
                    }
                }
                Some(Job::Refused(seq)) => self.close(seq),
                Some(Job::Pressed(seq, action)) => self.press(seq, action),
                Some(Job::Listen(plugin)) => self.deliver(&plugin),
                Some(Job::Unlisten(plugin)) => {
                    for (owner, action) in &self.pending {
                        if *owner == plugin {
                            self.sent.remove(&action.seq);
                        }
                    }
                }
                Some(Job::Received(seq)) => {
                    self.sent.remove(&seq);
                    self.pending.retain(|(_, action)| action.seq != seq);
                    self.save();
                }
                Some(Job::Release(plugin, done)) => {
                    self.release(&plugin);
                    let _ = done.send(());
                }
                Some(Job::Finish(done)) => {
                    for seq in self.active.keys().copied().collect::<Vec<_>>() {
                        self.close(seq);
                    }
                    let _ = done.send(());
                    break;
                }
                None => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_kernel::{Hears, Launch, Launching, Limits, Options, Runner};
    use fuyu_contracts_plugins::notifications::Action;
    use crate::words::Lang;

    struct Never;

    impl Runner for Never {
        fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
            unreachable!()
        }
    }

    #[tokio::test]
    async fn quiet_locked_replaced_closed_and_replayed_presses_are_separate() {
        let cover = Arc::new(std::sync::Mutex::new(Some(super::super::Cover::default())));
        let (slips, sent, folder) = super::super::tests::beneath(Lang::En, cover.clone());
        let slips = Arc::new(slips);
        let kernel = Kernel::new(Options {
            home: folder.path().join("home"),
            runner: Arc::new(Never),
            tells: Arc::new(|_| {}),
            locale: "en".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Limits::default(),
            runtime: tokio::runtime::Handle::current(),
        });
        let mut desk = Desk {
            kernel: kernel.downgrade(), slips: Arc::downgrade(&slips), active: HashMap::new(),
            next: 0, file: folder.path().join("pressed.json"), pending: Vec::new(),
            sent: HashSet::new(), streams: Streams::default(),
        };
        let post = |desk: &mut Desk, allowed| {
            let (reply, wait) = oneshot::channel();
            desk.show("tea".into(), Show {
                id: "n".into(), title: "ready".into(), replace: true,
                actions: vec![Action { action: "go".into(), label: "Open".into() }],
                ..Show::default()
            }, allowed, reply);
            wait
        };
        assert_eq!(post(&mut desk, false).await.unwrap().unwrap().state, DeliveryState::Unavailable);
        cover.lock().unwrap().as_mut().unwrap().locked = true;
        assert_eq!(post(&mut desk, true).await.unwrap().unwrap().state, DeliveryState::Unavailable);
        assert!(sent.0.lock().unwrap().is_empty());
        cover.lock().unwrap().as_mut().unwrap().locked = false;
        let before = post(&mut desk, true);
        let old = desk.next;
        let after = post(&mut desk, true);
        assert_eq!(before.await.unwrap().unwrap().state, DeliveryState::Unavailable);
        desk.press(old, Some("go".into()));
        assert!(desk.pending.is_empty());
        let seq = desk.next;
        desk.press(seq, Some("go".into()));
        desk.press(seq, Some("go".into()));
        assert_eq!(after.await.unwrap().unwrap().state, DeliveryState::Shown);
        let Loaded::Ready(saved) = store::load::<Vec<(String, Acted)>>(&desk.file) else { panic!() };
        assert_eq!(saved, vec![("tea".into(), Acted { id: "n".into(), seq, action: Some("go".into()) })]);
        let (jobs, inbox) = mpsc::channel();
        assert!(slips.direct.set(Mailbox(jobs)).is_ok());
        desk.pending = saved;
        let heard = app_system_base::flow::Heard::default();
        let mut listening = desk.streams.listen("tea", SERVICE, "acted", heard.out::<Acted>(), || {});
        assert!(app_system_base::flow::begin(&mut listening).is_pending());
        desk.deliver("other");
        assert!(heard.take().is_empty());
        desk.deliver("tea");
        desk.deliver("tea");
        assert_eq!(heard.take(), [serde_json::json!({"id":"n", "action":"go", "seq":seq})]);
        assert!(matches!(inbox.try_recv(), Ok(Job::Received(confirmed)) if confirmed == seq));
        let last = post(&mut desk, true);
        let late = desk.next;
        desk.release("tea");
        desk.press(late, None);
        assert_eq!(last.await.unwrap().unwrap().state, DeliveryState::Unavailable);
        assert!(desk.pending.is_empty());
    }
}

use std::sync::Mutex;

use fuyu_api::{Command, Inbound, PluginRuntime::{self, Node, Rust}, PointEntry};
use tokio::{sync::mpsc, time::{Duration, advance}};

use super::*;
use crate::{BATCH_LIMIT, PluginRecord, Running, WindowIdentity, unit::{After, pump::tests::setup_with_capacity}};

mod delivery;

fn surfaces() -> [Surface; 3] {
    [Surface::page("main"), Surface::new(Point::Window, "panel"), Surface::new(Point::Window, "panel#left")]
}

fn back() -> Action {
    Action::of(&("back", false, "原页"))
}

#[derive(Default)]
struct Receiver(Mutex<Vec<Vec<Inbound>>>);

impl Running for Receiver {
    fn stop(&self) {}

    fn turn(&self, count: u32, batch: Vec<u8>) {
        let messages: Vec<Inbound> = serde_json::from_slice(&batch).unwrap();
        assert_eq!(count as usize, messages.len());
        assert!(!messages.is_empty() && batch.len() <= BATCH_LIMIT);
        lock(&self.0).push(messages);
    }
}

impl Receiver {
    fn empty(&self) -> bool {
        lock(&self.0).is_empty()
    }

    fn one(&self) -> Vec<Inbound> {
        let mut batches = lock(&self.0);
        assert_eq!(batches.len(), 1);
        batches.pop().unwrap()
    }
}

struct Rig {
    kernel: Kernel,
    unit: Unit,
    mail: mpsc::UnboundedReceiver<Msg>,
}

impl Rig {
    fn new(runtime: PluginRuntime) -> Self {
        let (kernel, unit, mail) = setup_with_capacity(runtime, 2);
        let mut rig = Self { kernel, unit, mail };
        rig.replace(runtime);
        rig
    }

    fn replace(&mut self, runtime: PluginRuntime) {
        let mut package = self.unit.package.as_deref().unwrap().clone();
        let manifest = Arc::make_mut(&mut package.manifest);
        manifest.runtime = runtime;
        manifest.points = [(Point::IslandPage, "main"), (Point::Window, "panel")]
            .map(|(point, id)| PointEntry::new(point, id.into(), Default::default())).into();
        let mut receive = Command::new("receive".into(), Default::default());
        receive.accepts.push("text".into());
        manifest.commands = vec![receive];
        let package = Arc::new(package);
        let mut book = lock(&self.unit.shared.book);
        book.roster.plugins.get_mut(&*self.unit.id).unwrap().runtime = runtime;
        book.packages.insert(self.unit.id.clone(), package.clone());
        self.unit.package = Some(package);
    }

    fn run(&mut self) -> Arc<Receiver> {
        let receiver = Arc::new(Receiver::default());
        self.unit.phase = Phase::Running;
        self.unit.copy = Some(receiver.clone());
        self.unit.show(Status::Running);
        receiver
    }

    fn owner(&self) -> PluginState {
        let Some(PluginRecord::Installed(state)) = self.kernel.plugin_states().remove(&*self.unit.id) else { panic!() };
        state
    }

    fn bind(&self, at: &Surface, window: &WindowIdentity) -> impl Fn(&Action, Instant) -> Result<(), AnswerOutcome> + use<> {
        let window = (at.point == Point::Window).then(|| window.source());
        self.kernel.bind_escape(&self.unit.id, &self.owner(), at.clone(), window).unwrap()
    }

    async fn receive(&mut self, queued: usize) {
        let message = self.mail.try_recv().expect("宿主应已发出消息");
        assert!(matches!(message, Msg::Act { .. }));
        self.unit.hear(message).await;
        assert!(self.mail.is_empty());
        assert_eq!(self.unit.queue.len(), queued);
        self.untouched();
    }

    fn untouched(&self) {
        assert_eq!((self.unit.user_at, self.unit.unopened), (None, true));
        for seq in 1..=self.unit.next + 1 {
            let cause = self.unit.causes.of(Some(seq));
            assert!(cause.by_user.is_none() && cause.click.is_none() && cause.window.is_none());
        }
    }

    fn received(&self, receiver: &Receiver, at: &Surface, action: &Action, pressed: Instant) {
        let messages = receiver.one();
        let [Inbound::Act { surface, act, seq }] = &messages[..] else { panic!("只应收到一次返回") };
        assert_eq!(surface, at);
        assert_eq!(&act.action, action);
        assert!(act.list.is_none() && act.row.is_none() && act.value.is_none());
        let cause = self.unit.causes.of(Some(*seq));
        assert_eq!(cause.by_user, Some(pressed));
        assert!(cause.click.is_none() && cause.window.is_none());
        assert_eq!(cause.is_by_user(), pressed.elapsed() <= Duration::from_secs(10));
        assert_eq!(self.unit.user_at, cause.is_by_user().then_some(pressed));
        assert_eq!(self.unit.unopened, !cause.is_by_user());
    }
}

#[tokio::test(start_paused = true)]
async fn reinstall_before_post_in_mail_or_in_queue_cannot_take_the_old_press() {
    enum Swap { BeforePost, InMail, InQueue }
    for (before, after) in [(Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust)] {
        for at in surfaces() {
            for swap in [Swap::BeforePost, Swap::InMail, Swap::InQueue] {
                let mut rig = Rig::new(before);
                let first = rig.run();
                let window = WindowIdentity::new();
                let old = rig.bind(&at, &window);
                let owner = rig.owner();
                let package = Arc::downgrade(rig.unit.package.as_ref().unwrap());
                let pressed = Instant::now();
                if !matches!(swap, Swap::BeforePost) {
                    old(&back(), pressed).unwrap();
                    assert_eq!(rig.mail.len(), 1);
                }
                if matches!(swap, Swap::InQueue) { rig.receive(1).await; }
                rig.replace(after);
                let next = rig.run();
                assert!(package.upgrade().is_none());
                assert_eq!(old(&back(), pressed), Err(Stale));
                let source = (at.point == Point::Window).then(|| window.source());
                assert!(rig.kernel.bind_escape(&rig.unit.id, &owner, at.clone(), source).is_none());
                if matches!(swap, Swap::InMail) { rig.receive(0).await; }
                rig.unit.pump();
                assert!(first.empty() && next.empty() && rig.mail.is_empty() && rig.unit.calm());
                rig.untouched();
                advance(Duration::from_millis(5)).await;
                let now = Instant::now();
                rig.bind(&at, &window)(&back(), now).unwrap();
                rig.receive(1).await;
                rig.unit.pump();
                rig.received(&next, &at, &back(), now);
                rig.unit.heard(b"[]", true).await;
                rig.unit.pump();
                assert!(rig.unit.calm() && first.empty() && next.empty());
            }
        }
    }
}

#[tokio::test]
async fn changing_only_the_recipient_or_window_cancels_pending_work() {
    enum Change { Window, Channel, ActivePackage, RegisteredPackage, Since, Updating, Trial }
    for runtime in [Rust, Node] {
        for queued in [true, false] {
            for change in [Change::Window, Change::Channel, Change::ActivePackage, Change::RegisteredPackage,
                Change::Since, Change::Updating, Change::Trial]
            {
                let mut rig = Rig::new(runtime);
                let receiver = rig.run();
                let at = &surfaces()[2];
                let window = WindowIdentity::new();
                let send = rig.bind(at, &window);
                send(&back(), Instant::now()).unwrap();
                if queued { rig.receive(1).await; }
                let unit = &mut rig.unit;
                let (tx, other) = mpsc::unbounded_channel();
                let copy = Arc::new(unit.package.as_deref().unwrap().clone());
                match change {
                    Change::Window => drop(window),
                    Change::Channel => lock(&unit.shared.book).units.get_mut(&unit.id).unwrap().tx = tx,
                    Change::ActivePackage => unit.package = Some(copy),
                    Change::RegisteredPackage => { lock(&unit.shared.book).packages.insert(unit.id.clone(), copy); }
                    Change::Since => lock(&unit.shared.book).roster.plugins.get_mut(&*unit.id).unwrap().since += 1,
                    Change::Updating => lock(&unit.shared.book).roster.plugins.get_mut(&*unit.id).unwrap().updating = Some("b".into()),
                    Change::Trial => unit.trial = Some(tokio::sync::oneshot::channel().0),
                }
                if !queued { rig.receive(0).await; }
                rig.unit.pump();
                assert!(receiver.empty() && rig.unit.calm() && rig.mail.is_empty() && other.is_empty());
                rig.untouched();
            }
        }
    }
}

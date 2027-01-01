mod delivery;
mod replacement;

use std::sync::Mutex;

use fuyu_api::{Command, Inbound, PluginRuntime::{self, Node, Rust}, PointEntry, view::Action};
use serde_json::{Value, json};
use tokio::{sync::{mpsc, oneshot}, time::{Duration, advance}};

use super::*;
use crate::{BATCH_LIMIT, PluginRecord, Running, WindowIdentity, unit::{After, is_fresh, pump::tests::setup_with_capacity}};

const SEAL: &str = "确认:二\r\n三";
const UPDATES: [(PluginRuntime, PluginRuntime); 4] = [(Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust)];

fn surfaces() -> [Surface; 5] {
    [
        Surface::new(Point::Window, "dock#left"),
        Surface::new(Point::Window, "dock#right"),
        Surface::new(Point::Window, "normal"),
        Surface::new(Point::Widget, "card").with_instance(Some("1".into())),
        Surface::new(Point::Widget, "card").with_instance(Some("desktop/1".into())),
    ]
}

fn input(value: Value) -> UserAct {
    UserAct::new(Action::of(&false)).with_list(Some("files".into())).with_row(Some("a#2".into())).with_value(Some(value))
}

fn package(unit: &Unit, runtime: PluginRuntime) -> Arc<Package> {
    let mut package = unit.package.as_deref().unwrap().clone();
    let manifest = Arc::make_mut(&mut package.manifest);
    manifest.runtime = runtime;
    manifest.points = [(Point::Window, "dock"), (Point::Window, "normal"), (Point::Widget, "card")]
        .map(|(point, id)| PointEntry::new(point, id.into(), Default::default())).into();
    let mut receive = Command::new("receive".into(), Default::default());
    receive.accepts.push("text".into());
    manifest.commands = vec![receive];
    Arc::new(package)
}

fn register(unit: &Unit, package: Arc<Package>) {
    let mut book = lock(&unit.shared.book);
    book.roster.plugins.get_mut(&*unit.id).unwrap().runtime = package.manifest.runtime;
    book.packages.insert(unit.id.clone(), package);
}

#[derive(Default)]
struct Author(Mutex<Vec<Vec<Inbound>>>);

impl Running for Author {
    fn stop(&self) {}

    fn turn(&self, count: u32, batch: Vec<u8>) {
        let messages = serde_json::from_slice::<Vec<Inbound>>(&batch).unwrap();
        assert_eq!(messages.len(), count as usize);
        assert!(!messages.is_empty() && batch.len() <= BATCH_LIMIT);
        lock(&self.0).push(messages);
    }
}

impl Author {
    fn running(unit: &mut Unit) -> Arc<Self> {
        let author = Arc::new(Self::default());
        unit.phase = Phase::Running;
        unit.copy = Some(author.clone());
        unit.show(Status::Running);
        author
    }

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
        let (kernel, mut unit, mail) = setup_with_capacity(runtime, 2);
        let first = package(&unit, runtime);
        register(&unit, first.clone());
        unit.package = Some(first);
        Self { kernel, unit, mail }
    }

    fn owner(&self) -> PluginState {
        let Some(PluginRecord::Installed(state)) = self.kernel.plugin_states().remove(&*self.unit.id) else { panic!() };
        state
    }

    fn bind(&self, at: &Surface) -> impl Fn(UserAct, String, Instant) -> bool + Send + use<> {
        self.kernel.bind_page_press(&self.unit.id, &self.owner(), at.clone()).unwrap()
    }

    async fn receive(&mut self, queued: usize) {
        let before = self.mail.len();
        let msg = self.mail.try_recv().unwrap();
        assert!(matches!(msg, Msg::Act { .. }));
        self.unit.hear(msg).await;
        assert_eq!(self.mail.len(), before - 1);
        assert_eq!(self.unit.queue.len(), queued);
        self.untouched();
    }

    fn untouched(&self) {
        assert_eq!((self.unit.user_at, self.unit.unopened), (None, true));
        for id in 1..=self.unit.next + 1 {
            let cause = self.unit.causes.of(Some(id));
            assert!(cause.by_user.is_none() && cause.click.is_none() && cause.window.is_none());
        }
    }

    fn expect(&self, msg: &Inbound, at: &Surface, pressed: Instant, value: Value, seal: &str) {
        let Inbound::Act { seq, surface, act } = msg else { panic!("应收到页面动作") };
        assert_eq!(surface, at);
        assert_eq!(act.action, Action::of(&false));
        assert_eq!(act.list.as_deref(), Some("files"));
        assert_eq!(act.row.as_deref(), Some("a#2"));
        assert_eq!(act.value, Some(value));
        let cause = self.unit.causes.of(Some(*seq));
        assert_eq!(cause.by_user, Some(pressed));
        assert!(cause.window.is_none());
        let caller = cause.by(&self.unit.id).caller();
        assert_eq!(caller.by_user, pressed.elapsed() <= Duration::from_secs(10));
        if !caller.by_user || seal.is_empty() {
            assert!(caller.click.is_none());
        } else {
            let click = caller.click.unwrap();
            assert!(click.take(seal) && !click.take(seal));
        }
    }
}

#[tokio::test(start_paused = true)]
async fn two_presses_keep_their_full_targets_values_and_independent_times() {
    for runtime in [Rust, Node] {
        for at in surfaces() {
            let mut rig = Rig::new(runtime);
            let author = Author::running(&mut rig.unit);
            let send = rig.bind(&at);
            let first = Instant::now();
            advance(Duration::from_millis(850)).await;
            assert!(send(input(json!(false)), SEAL.into(), first));
            let second = Instant::now();
            assert!(send(input(json!(false)), SEAL.into(), second));
            assert_eq!(rig.mail.len(), 2);
            advance(Duration::from_millis(300)).await;
            rig.receive(1).await;
            rig.receive(2).await;
            assert!(author.empty() && !is_fresh(first) && is_fresh(second));
            rig.unit.pump();
            let batch = author.one();
            assert_eq!(batch.len(), 2);
            rig.expect(&batch[0], &at, first, json!(false), SEAL);
            rig.expect(&batch[1], &at, second, json!(false), SEAL);
            assert_eq!((rig.unit.user_at, rig.unit.unopened), (Some(second), false));
            rig.unit.heard(b"[]", true).await;
            rig.unit.pump();
            assert!(rig.unit.calm() && author.empty() && rig.mail.is_empty());
        }
    }
}

#[tokio::test]
async fn only_complete_declared_targets_with_an_original_install_can_bind() {
    for runtime in [Rust, Node] {
        let rig = Rig::new(runtime);
        let id = &rig.unit.id;
        let owner = rig.owner();
        for bad in [
            Surface::page("dock"), Surface::new(Point::Settings, "card"), Surface::new(Point::Window, "other"),
            Surface::new(Point::Window, "dock#"), Surface::new(Point::Window, "dock#one#two"),
            Surface::new(Point::Window, "dock").with_instance(Some("one".into())),
            Surface::new(Point::Widget, "card"), Surface::new(Point::Widget, "card").with_instance(Some("".into())),
            Surface::new(Point::Widget, "dock").with_instance(Some("desktop/1".into())),
        ] {
            assert!(rig.kernel.bind_page_press(id, &owner, bad).is_none());
        }
        let at = surfaces()[0].clone();
        let send = rig.bind(&at);
        assert!(!send(UserAct::default(), SEAL.into(), Instant::now()));
        {
            let _busy = lock(&rig.unit.shared.book);
            assert!(!send(input(json!(false)), SEAL.into(), Instant::now()));
        }
        let original = lock(&rig.unit.shared.book).packages.remove(id).unwrap();
        let unknown = rig.owner();
        register(&rig.unit, original);
        assert!(rig.kernel.bind_page_press(id, &unknown, at).is_none());
        assert!(rig.mail.is_empty() && rig.unit.queue.is_empty());
        rig.untouched();
    }
}

#[tokio::test]
async fn ordinary_press_from_keeps_its_native_window() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let author = Author::running(&mut rig.unit);
        let window = WindowIdentity::new();
        rig.kernel.press_from(&rig.unit.id, surfaces()[0].clone(), input(json!(false)), SEAL.into(), window.source());
        rig.unit.hear(rig.mail.try_recv().unwrap()).await;
        rig.unit.pump();
        let batch = author.one();
        let [Inbound::Act { seq, .. }] = &batch[..] else { panic!("应只收到一次普通操作") };
        assert_eq!(rig.unit.causes.of(Some(*seq)).window, Some(window.source()));
    }
}

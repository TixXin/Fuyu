mod delivery;

use std::sync::{Arc, Mutex};

use fuyu_api::{Inbound, PluginRuntime::{self, Node, Rust}, PointEntry, view::Action};
use serde_json::{Value, json};
use tokio::{sync::{mpsc, oneshot}, time::{Duration, advance}};

use super::*;
use crate::{PluginRecord, Running, Status, Why, unit::pump::tests::setup};

const SEAL: &str = "confirm:one";
const UPDATES: [(PluginRuntime, PluginRuntime); 4] = [
    (Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust),
];

fn surface() -> Surface {
    Surface::new(Point::Settings, "sample")
}

fn input(value: Option<Value>) -> UserAct {
    UserAct::new(Action::of(&false)).with_list(Some("items".into()))
        .with_row(Some("row#2".into())).with_value(value)
}

fn package(unit: &Unit, runtime: PluginRuntime) -> Arc<Package> {
    let mut next = unit.package.as_deref().unwrap().clone();
    let manifest = Arc::make_mut(&mut next.manifest);
    manifest.runtime = runtime;
    manifest.points = vec![PointEntry::new(Point::Settings, surface().id, Default::default())];
    Arc::new(next)
}

fn register(unit: &Unit, package: Arc<Package>) {
    let mut book = lock(&unit.shared.book);
    book.roster.plugins.get_mut(&*unit.id).unwrap().runtime = package.manifest.runtime;
    book.packages.insert(unit.id.clone(), package);
}

#[derive(Default)]
struct Author(Mutex<Vec<(u64, UserAct)>>);

impl Running for Author {
    fn stop(&self) {}

    fn turn(&self, count: u32, batch: Vec<u8>) {
        let messages = serde_json::from_slice::<Vec<Inbound>>(&batch).unwrap();
        assert_eq!(messages.len(), count as usize);
        for message in messages {
            if let Inbound::Act { seq, surface: at, act } = message {
                assert_eq!(at, surface());
                assert_eq!(act.action, Action::of(&false));
                assert_eq!(act.list.as_deref(), Some("items"));
                assert_eq!(act.row.as_deref(), Some("row#2"));
                lock(&self.0).push((seq, act));
            }
        }
    }
}

impl Author {
    fn running(unit: &mut Unit) -> Arc<Self> {
        let author = Arc::new(Self::default());
        unit.copy = Some(author.clone());
        unit.phase = Phase::Running;
        unit.show(Status::Running);
        author
    }

    fn empty(&self) -> bool {
        lock(&self.0).is_empty()
    }

    fn one(&self, unit: &Unit, at: Instant, value: Option<Value>, seal: &str) {
        let messages = lock(&self.0);
        let [(seq, act)] = &messages[..] else { panic!("应只收到一次动作") };
        assert_eq!(act.value, value);
        let cause = unit.causes.of(Some(*seq));
        assert_eq!((cause.by_user, unit.user_at, unit.unopened), (Some(at), Some(at), false));
        assert!(cause.window.is_none());
        let caller = cause.by(&unit.id).caller();
        assert_eq!(caller.by_user, at.elapsed() <= Duration::from_secs(10));
        if seal.is_empty() || !caller.by_user {
            assert!(caller.click.is_none());
        } else {
            let click = caller.click.unwrap();
            assert!(click.take(seal) && !click.take(seal));
        }
    }
}

struct Rig {
    kernel: Kernel,
    unit: Unit,
    mail: mpsc::UnboundedReceiver<Msg>,
}

impl Rig {
    fn new(runtime: PluginRuntime) -> Self {
        let (kernel, mut unit, mail) = setup(runtime);
        let first = package(&unit, runtime);
        register(&unit, first.clone());
        unit.package = Some(first);
        Self { kernel, unit, mail }
    }

    fn owner(&self) -> PluginState {
        let Some(PluginRecord::Installed(owner)) = self.kernel.plugin_states().remove(&*self.unit.id) else { panic!() };
        owner
    }

    fn post(&self, owner: &PluginState, value: Option<Value>, seal: &str) -> bool {
        self.kernel.press_settings(&self.unit.id, owner, surface(), input(value), seal.into())
    }

    async fn receive(&mut self, queued: bool) {
        assert_eq!(self.mail.len(), 1);
        self.unit.hear(self.mail.try_recv().unwrap()).await;
        assert_eq!(self.unit.queue.len(), usize::from(queued));
        assert!(self.mail.is_empty() && self.unit.user_at.is_none() && self.unit.unopened);
    }
}

#[tokio::test(start_paused = true)]
async fn replacing_the_same_version_at_each_boundary_rejects_only_the_old_event() {
    enum Swap { BeforePost, InMail, InQueue }
    for (before, after) in UPDATES {
        for (value, seal) in [(Some(json!("原文")), ""), (None, SEAL)] {
            for swap in [Swap::BeforePost, Swap::InMail, Swap::InQueue] {
                let mut rig = Rig::new(before);
                let first = Author::running(&mut rig.unit);
                let old = rig.owner();
                let weak = Arc::downgrade(rig.unit.package.as_ref().unwrap());
                if !matches!(swap, Swap::BeforePost) {
                    assert!(rig.post(&old, value.clone(), seal));
                }
                if matches!(swap, Swap::InQueue) {
                    rig.receive(true).await;
                }
                let next = package(&rig.unit, after);
                register(&rig.unit, next.clone());
                rig.unit.package = Some(next);
                assert!(weak.upgrade().is_none());
                let second = Author::running(&mut rig.unit);
                match swap {
                    Swap::BeforePost => assert!(!rig.post(&old, value.clone(), seal)),
                    Swap::InMail => rig.receive(false).await,
                    Swap::InQueue => assert_eq!(rig.unit.queue.len(), 1),
                }
                rig.unit.pump();
                assert!(first.empty() && second.empty() && rig.unit.calm() && rig.mail.is_empty());
                assert_eq!((rig.unit.next, rig.unit.user_at, rig.unit.unopened), (0, None, true));
                advance(Duration::from_secs(2)).await;
                let pressed = Instant::now();
                assert!(rig.post(&rig.owner(), value.clone(), seal));
                rig.receive(true).await;
                rig.unit.pump();
                second.one(&rig.unit, pressed, value.clone(), seal);
                assert!(first.empty());
            }
        }
    }
}

#[tokio::test]
async fn missing_proof_invalid_surface_and_withdrawn_declarations_do_not_post() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let original = lock(&rig.kernel.0.book).packages.remove(&rig.unit.id).unwrap();
        let unknown = rig.owner();
        register(&rig.unit, original);
        assert!(!rig.post(&unknown, None, SEAL));
        let owner = rig.owner();
        for at in [Surface::page("sample"), Surface::new(Point::Settings, "other"),
            surface().with_instance(Some("widget".into()))] {
            assert!(!rig.kernel.press_settings(&rig.unit.id, &owner, at, input(None), SEAL.into()));
        }
        assert!(!rig.kernel.press_settings(&rig.unit.id, &owner, surface(), UserAct::default(), SEAL.into()));
        let mut withdrawn = package(&rig.unit, runtime);
        Arc::make_mut(&mut Arc::make_mut(&mut withdrawn).manifest).points[0].kind = Point::Widget;
        register(&rig.unit, withdrawn);
        assert!(!rig.post(&rig.owner(), None, SEAL));
        register(&rig.unit, rig.unit.package.clone().unwrap());
        rig.mail.close();
        assert!(!rig.post(&owner, None, SEAL));
        assert!(rig.mail.is_empty() && !rig.unit.wants_to_run() && rig.unit.user_at.is_none());
    }
}

#[tokio::test]
async fn losing_either_package_the_channel_or_an_active_registration_stops_delivery() {
    enum Lost { Registered, Active, Channel, Enabled, Runtime, Stable, Folder, Running, Open }
    use Lost::*;
    for queued in [false, true] {
        for lost in [Registered, Active, Channel, Enabled, Runtime, Stable, Folder, Running, Open] {
            let mut rig = Rig::new(Node);
            let author = Author::running(&mut rig.unit);
            let owner = rig.owner();
            assert!(rig.post(&owner, Some(json!(false)), SEAL));
            if queued {
                rig.receive(true).await;
            }
            let (tx, other) = mpsc::unbounded_channel();
            let unit = &mut rig.unit;
            let replacement = Arc::new(unit.package.as_deref().unwrap().clone());
            {
                let mut book = lock(&rig.kernel.0.book);
                match lost {
                    Registered => { book.packages.insert(unit.id.clone(), replacement); }
                    Active => unit.package = Some(replacement),
                    Channel => book.units.get_mut(&unit.id).unwrap().tx = tx,
                    Enabled => { book.roster.turn_off(&unit.id, Why::User); }
                    Runtime => { book.roster.missing_runtime.insert(unit.id.to_string()); }
                    Stable => book.roster.plugins.get_mut(&*unit.id).unwrap().updating = Some("trial".into()),
                    Folder => book.roster.plugins.get_mut(&*unit.id).unwrap().folder = "b".into(),
                    Running => *lock(&unit.status) = Status::Updating,
                    Open => unit.closing = true,
                }
            }
            if !queued {
                rig.receive(false).await;
            }
            rig.unit.pump();
            assert!(author.empty() && rig.mail.is_empty() && other.is_empty() && rig.unit.calm());
            assert_eq!((rig.unit.next, rig.unit.user_at, rig.unit.unopened), (0, None, true));
            if matches!(lost, Enabled | Runtime | Stable | Folder | Running) {
                assert!(!rig.post(&owner, None, SEAL));
                assert!(rig.mail.is_empty());
            }
        }
    }
}

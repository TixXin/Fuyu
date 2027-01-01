mod delivery;
mod gesture;

use std::{sync::Mutex, task::{Context, Waker}};

use fuyu_api::{BoxFuture, PluginRuntime::{self, Node, Rust}, Point, PointEntry};
use serde_json::json;
use tokio::{sync::oneshot, time::{Duration, advance}};

use super::*;
use crate::{
    Limits, News, OpenTarget, PluginRecord, Running, Why, fake::World,
    unit::{Phase, UnitSeed},
};

const ID: &str = "@sample/action";
const REPLACEMENTS: [(PluginRuntime, PluginRuntime); 4] = [
    (Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust),
];
type Request = BoxFuture<'static, Result<Vec<u8>, Failure>>;

fn post(request: &mut Request) {
    assert!(request.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
}

fn manifest(runtime: PluginRuntime) -> Manifest {
    let mut command = Command::new("save".into(), Default::default());
    command.opens_island = true;
    command.extra.insert("view".into(), json!("result"));
    command.extra.insert("view_setting".into(), json!("destination"));
    let block = serde_json::from_value(json!({
        "id": "submit", "kind": "action", "command": "save",
        "confirm": {"zh": "确定？", "en": "Confirm?"}
    })).unwrap();
    Manifest::new(ID.into(), "1".into(), "MIT".into(), Default::default(), Default::default(), "i".into())
        .with_runtime(runtime).with_commands(vec![command]).with_settings_blocks(vec![block])
        .with_points(vec![
            PointEntry::new(Point::IslandPage, "result".into(), Default::default()),
            PointEntry::new(Point::Window, "dialog".into(), Default::default()),
        ])
}

#[derive(Default)]
struct Author(Mutex<Vec<Inbound>>);

impl Running for Author {
    fn stop(&self) {}

    fn turn(&self, count: u32, batch: Vec<u8>) {
        let messages: Vec<Inbound> = serde_json::from_slice(&batch).unwrap();
        assert_eq!(messages.len(), count as usize);
        assert!(batch.len() <= crate::BATCH_LIMIT);
        lock(&self.0).extend(messages);
    }
}

impl Author {
    fn commands(&self) -> Vec<u64> {
        lock(&self.0).iter().filter_map(|message| {
            let Inbound::Command { id, input, .. } = message else { return None };
            assert!(input.is_none());
            Some(*id)
        }).collect()
    }
}

struct Rig {
    world: World,
    unit: Unit,
    mail: mpsc::UnboundedReceiver<Msg>,
    author: Arc<Author>,
}

impl Rig {
    fn new(runtime: PluginRuntime) -> Self {
        let world = World::with(Limits { queued: 2, ask: Duration::from_secs(30), ..Default::default() });
        world.fakes.node.store(true, Ordering::SeqCst);
        let (tx, mail) = mpsc::unbounded_channel();
        let seed = UnitSeed {
            id: ID.into(), shared: world.kernel.0.clone(), tx,
            status: Arc::new(Mutex::new(Status::Idle)), slowed: Arc::default(),
        };
        let unit = Unit::new(&seed);
        lock(&unit.shared.book).units.insert(seed.id, UnitHandle {
            tx: seed.tx, status: seed.status, slowed: seed.slowed, gate: Arc::default(), task: Arc::default(),
        });
        let mut rig = Self { world, unit, mail, author: Arc::default() };
        rig.replace(manifest(runtime));
        rig
    }

    fn package(&self, manifest: Manifest) -> Arc<Package> {
        Arc::new(Package {
            id: ID.into(), folder: self.unit.shared.packages().join("one"),
            code: Some("sample".into()), manifest: Arc::new(manifest),
        })
    }

    fn register(&self, package: &Arc<Package>) {
        let mut book = lock(&self.unit.shared.book);
        let entry = json!({"version":"1","since":1,"folder":"one","runtime":package.manifest.runtime});
        book.roster.plugins.insert(ID.into(), serde_json::from_value(entry).unwrap());
        book.packages.insert(ID.into(), package.clone());
    }

    fn replace(&mut self, manifest: Manifest) {
        let package = self.package(manifest);
        self.register(&package);
        self.unit.package = Some(package);
        self.unit.phase = Phase::Idle;
        self.unit.show(Status::Idle);
        self.unit.copy = None;
        self.author = Arc::default();
    }

    fn running(&mut self) {
        self.unit.phase = Phase::Running;
        self.unit.show(Status::Running);
        self.unit.copy = Some(self.author.clone());
    }

    fn owner(&self) -> PluginState {
        let Some(PluginRecord::Installed(owner)) = self.world.kernel.plugin_states().remove(ID) else { panic!() };
        owner
    }

    fn request(&self, owner: &PluginState) -> Request {
        let manifest = &self.unit.package.as_ref().unwrap().manifest;
        self.world.kernel.settings_action_for(ID, owner, &manifest.settings_blocks[0], &manifest.commands[0])
    }

    fn send(&self) -> Request {
        let mut request = self.request(&self.owner());
        post(&mut request);
        assert_eq!(self.mail.len(), 1);
        request
    }

    async fn receive(&mut self, queued: usize) {
        let msg = self.mail.try_recv().unwrap();
        assert!(matches!(msg, Msg::Ask(_)));
        self.unit.hear(msg).await;
        assert_eq!(self.unit.queue.len(), queued);
        self.untouched();
    }

    fn opened(&self) -> Vec<(Point, OpenTarget)> {
        lock(&self.world.news).iter().filter_map(|news| match news {
            News::Open { plugin, page, by_user } => {
                assert_eq!(plugin.as_ref(), ID);
                assert!(by_user);
                Some((Point::IslandPage, page.clone()))
            }
            News::OpenWindow { plugin, window, .. } => {
                assert_eq!(plugin.as_ref(), ID);
                Some((Point::Window, window.clone()))
            }
            _ => None,
        }).collect()
    }

    fn untouched(&self) {
        assert!(self.opened().is_empty() && self.author.commands().is_empty());
        assert!(self.unit.waiting.is_empty() && self.unit.user_at.is_none() && self.unit.unopened);
        assert!(self.unit.causes.of(Some(1)).by_user.is_none());
        assert_eq!(self.world.fakes.launches.load(Ordering::SeqCst), 0);
    }

    async fn done(&mut self, id: u64) {
        let answer = json!([{"done":{"id":id,"body":id}}]);
        self.unit.heard(answer.to_string().as_bytes(), true).await;
    }
}

#[tokio::test]
async fn neither_runtime_can_inherit_a_confirmed_action_even_with_identical_declarations() {
    enum Swap { BeforeCapture, BeforePoll, InMail, InQueue, BeforeResult }
    for (before, after) in REPLACEMENTS {
        for when in [Swap::BeforeCapture, Swap::BeforePoll, Swap::InMail, Swap::InQueue, Swap::BeforeResult] {
            let mut rig = Rig::new(before);
            let owner = rig.owner();
            let original = Arc::downgrade(rig.unit.package.as_ref().unwrap());
            let first = rig.author.clone();
            let request = match when {
                Swap::BeforeCapture => None,
                Swap::BeforePoll => Some(rig.request(&owner)),
                Swap::InMail => Some(rig.send()),
                Swap::InQueue | Swap::BeforeResult => {
                    let pending = rig.send();
                    rig.receive(1).await;
                    if matches!(when, Swap::BeforeResult) {
                        rig.running();
                        rig.unit.pump();
                        assert_eq!(first.commands(), [1]);
                        rig.done(1).await;
                    }
                    Some(pending)
                }
            };
            rig.replace(manifest(after));
            assert!(original.upgrade().is_none());
            if matches!(when, Swap::InMail) {
                rig.receive(0).await;
            }
            rig.running();
            rig.unit.pump();
            let failed = request.unwrap_or_else(|| rig.request(&owner)).await.unwrap_err();
            assert!(failed.is(Failure::PEER_GONE));
            assert!(rig.mail.is_empty() && rig.unit.calm() && !rig.unit.wants_to_run());
            assert!(rig.author.commands().is_empty());
            if matches!(when, Swap::BeforeResult) {
                let opened = rig.opened();
                assert_eq!(opened.len(), 1);
                let (kind, page) = &opened[0];
                assert!(page.is_bound() && page.try_enter(&rig.world.kernel, ID, *kind).is_none());
            } else {
                assert!(first.commands().is_empty());
                rig.untouched();
            }
        }
    }
}

#[tokio::test]
async fn missing_ambiguous_or_different_declarations_never_reach_the_mailbox() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let original = manifest(runtime);
        for case in 0..10 {
            let mut installed = original.clone();
            let mut block = original.settings_blocks[0].clone();
            let mut command = original.commands[0].clone();
            match case {
                0 => installed.commands.clear(),
                1 => installed.settings_blocks.clear(),
                2 => installed.commands.push(command.clone()),
                3 => installed.settings_blocks.push(block.clone()),
                4 => {
                    block.kind = BlockKind::Note;
                    installed.settings_blocks[0] = block.clone();
                }
                5 => block.id = "other".into(),
                6 => block.confirm = None,
                7 => command.opens_island = false,
                8 => {
                    command.id = "other".into();
                    installed.commands.push(command.clone());
                }
                _ => {
                    command.id.clear();
                    block.command.clear();
                    installed.commands[0] = command.clone();
                    installed.settings_blocks[0] = block.clone();
                }
            }
            rig.replace(installed);
            let failure = rig.world.kernel.settings_action_for(ID, &rig.owner(), &block, &command).await.unwrap_err();
            assert!(failure.is(Failure::BAD_PARAMS));
            assert!(rig.mail.is_empty() && !rig.unit.wants_to_run());
            rig.untouched();
        }
    }
}

#[tokio::test]
async fn an_unknown_owner_or_changed_install_date_cannot_be_repaired_by_a_name_lookup() {
    let rig = Rig::new(Rust);
    let package = lock(&rig.unit.shared.book).packages.remove(ID).unwrap();
    let missing = rig.owner();
    rig.register(&package);
    let mut old = rig.owner();
    old.since += 1;
    for owner in [missing, old] {
        assert!(rig.request(&owner).await.unwrap_err().is(Failure::PEER_GONE));
    }
    assert!(rig.mail.is_empty());
    rig.untouched();
}

#[tokio::test]
async fn replacing_only_the_unit_invalidates_unpolled_queued_and_completed_requests() {
    for stage in 0..4 {
        let mut rig = Rig::new(Node);
        let mut pending = rig.request(&rig.owner());
        if stage > 0 { post(&mut pending); }
        if stage > 1 { rig.receive(1).await; }
        if stage == 3 {
            rig.running();
            rig.unit.pump();
            rig.done(1).await;
        }
        let (other, mailbox) = mpsc::unbounded_channel();
        lock(&rig.unit.shared.book).units.get_mut(ID).unwrap().tx = other;
        if stage == 1 { rig.receive(0).await; }
        rig.running();
        rig.unit.pump();
        assert!(pending.await.unwrap_err().is(Failure::PEER_GONE));
        assert!(mailbox.is_empty() && rig.mail.is_empty() && rig.unit.calm());
        if stage != 3 { rig.untouched(); }
    }
}

#[tokio::test]
async fn sharing_the_manifest_and_channel_is_not_enough_after_capture() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let pending = rig.send();
        rig.receive(1).await;
        let replacement = Arc::new(rig.unit.package.as_deref().unwrap().clone());
        rig.register(&replacement);
        rig.unit.package = Some(replacement);
        rig.running();
        rig.unit.pump();
        assert!(pending.await.unwrap_err().is(Failure::PEER_GONE));
        assert!(rig.unit.calm() && rig.unit.next == 0);
        rig.untouched();
    }
}

#[tokio::test]
async fn an_action_without_an_entry_point_cannot_wake_the_unit() {
    let mut rig = Rig::new(Node);
    let mut package = rig.package(manifest(Node));
    Arc::make_mut(&mut package).code = None;
    rig.register(&package);
    rig.unit.package = Some(package);
    assert!(rig.request(&rig.owner()).await.unwrap_err().is(Failure::NOT_READY));
    assert!(rig.mail.is_empty() && !rig.unit.wants_to_run());
    rig.untouched();
}

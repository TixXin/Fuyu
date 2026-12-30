use std::{fs, path::PathBuf, time::Duration};

use super::*;
use crate::{News, Patience, fake::{World, plain, quiet}, unit::UnitSeed};

const ID: &str = "@sample/cards";
const POINTS: &str = r#"points = [
    { kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } },
    { kind = "widget/v2", id = "clock", title = { zh = "钟", en = "Clock" } }
]"#;

fn package(world: &World, runtime: PluginRuntime, script: &str) -> PathBuf {
    let more = format!("runtime = \"{}\"\n{POINTS}", runtime.as_str());
    let folder = world.package(ID, "1.0.0", script, &more);
    if runtime == Node {
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    folder
}

struct Rig {
    world: World,
    unit: Unit,
    mail: mpsc::UnboundedReceiver<Msg>,
}

impl Rig {
    async fn new(runtime: PluginRuntime) -> Self {
        let world = World::new();
        world.fakes.node.store(true, Ordering::SeqCst);
        world.fakes.script("original", quiet);
        let (tx, mail) = mpsc::unbounded_channel();
        let seed = UnitSeed {
            id: ID.into(), shared: world.kernel.0.clone(), tx,
            status: Arc::new(Mutex::new(Status::Off { why: None })), slowed: Arc::default(),
        };
        let unit = Unit::new(&seed);
        lock(&seed.shared.book).units.insert(seed.id, UnitHandle {
            tx: seed.tx, status: seed.status, slowed: seed.slowed, gate: Arc::default(), task: Arc::default(),
        });
        let folder = package(&world, runtime, "original");
        world.kernel.install(folder, false, Patience::User).await.unwrap();
        let mut rig = Self { world, unit, mail };
        let Msg::On { package, .. } = rig.mail.try_recv().unwrap() else { panic!() };
        rig.unit.hear(Msg::On { package, start: false }).await;
        assert_eq!(rig.world.kernel.status(ID), Some(Status::Idle));
        rig
    }

    fn post(&self, target: &Surface) -> oneshot::Receiver<Status> {
        let kernel = &self.world.kernel;
        kernel.visible_for(ID, &owner(kernel, ID), target.clone(), true).unwrap()
    }

    async fn next(&mut self, expected: impl FnOnce(&Msg) -> bool) {
        let msg = tokio::time::timeout(Duration::from_secs(10), self.mail.recv()).await.unwrap().unwrap();
        assert!(expected(&msg));
        self.unit.hear(msg).await;
    }

    async fn batch(&mut self) {
        self.unit.pump();
        self.next(|msg| matches!(msg, Msg::Answer { .. })).await;
    }

    async fn launch(&mut self) {
        self.next(|msg| matches!(msg, Msg::Launched { .. })).await;
        self.batch().await;
        assert!(matches!(self.unit.phase, Phase::Running));
    }

    fn effects(&self, launches: usize, visible: &[Surface], changed: &[Surface], probes: usize) {
        assert_eq!(self.world.fakes.launches.load(Ordering::SeqCst), launches);
        let mut shown = Vec::new();
        let mut renders = 0;
        for (_, text) in lock(&self.world.fakes.heard).iter() {
            match serde_json::from_str::<Inbound>(text).unwrap() {
                Inbound::Visible { surface, visible: true } => shown.push(surface),
                Inbound::Render { surface, .. } if surface == Surface::page("main") => renders += 1,
                Inbound::Start(_) | Inbound::Stop { .. } => {}
                _ => panic!("意外的插件消息 {text}"),
            }
        }
        assert_eq!(shown, visible);
        assert_eq!(renders, probes);
        let redraws: Vec<_> = lock(&self.world.news).iter().filter_map(|item| match item {
            News::Changed { surface, .. } => Some(surface.clone()),
            _ => None,
        }).collect();
        assert_eq!(redraws, changed);
    }

    async fn close(mut self) {
        self.unit.end_run(false).await;
        drop((self.unit, self.mail));
        self.world.kernel.close().await;
    }
}

#[tokio::test]
async fn duplicate_idle_recovery_wakes_once_and_replays_only_the_confirmed_card() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime).await;
        let card = widget("desktop/b/1");
        let first = rig.post(&card);
        let second = rig.post(&card);
        assert_eq!(rig.mail.len(), 2);
        untouched(&rig.unit);
        rig.next(|msg| matches!(msg, Msg::VisibleFor(..))).await;
        assert_eq!(first.await.unwrap(), Status::Idle);
        assert!(matches!(rig.unit.phase, Phase::Launching));
        rig.next(|msg| matches!(msg, Msg::VisibleFor(..))).await;
        assert_eq!(second.await.unwrap(), Status::Starting);
        assert_eq!(rig.unit.visible, [card.clone()].into());
        assert!(!rig.unit.unopened && rig.unit.wants_to_run());
        rig.launch().await;
        rig.batch().await;
        let again = rig.post(&card);
        rig.next(|msg| matches!(msg, Msg::VisibleFor(..))).await;
        assert_eq!(again.await.unwrap(), Status::Running);
        assert!(rig.unit.calm() && rig.mail.is_empty());
        let only = [card];
        rig.effects(1, &only, &only, 0);
        rig.close().await;
    }
}

#[tokio::test]
async fn trial_and_rollback_replay_the_existing_page_but_never_admit_a_late_card() {
    for (from, to) in SWAPS {
        for reject in [false, true] {
            let mut rig = Rig::new(from).await;
            let page = Surface::page("main");
            let card = widget("desktop/2");
            let visible = rig.post(&page);
            rig.next(|msg| matches!(msg, Msg::VisibleFor(..))).await;
            assert_eq!(visible.await.unwrap(), Status::Idle);
            rig.launch().await;
            rig.batch().await;
            let old = owner(&rig.world.kernel, ID);
            let receipt = rig.post(&card);
            let late = rig.mail.try_recv().unwrap();
            rig.world.fakes.script("candidate", move || plain(&[], move |message, out| {
                if reject && let Inbound::Render { id, .. } = message {
                    out.said.pop();
                    out.done(*id, serde_json::Value::Null);
                }
                Ok(())
            }));
            let folder = package(&rig.world, to, "candidate");
            let kernel = rig.world.kernel.clone();
            let update = tokio::spawn(async move { kernel.install(folder, false, Patience::User).await });
            rig.next(|msg| matches!(msg, Msg::Released(_))).await;
            rig.next(|msg| matches!(msg, Msg::Rest { .. })).await;
            rig.unit.tick().await;
            rig.batch().await;
            rig.next(|msg| matches!(msg, Msg::Try { .. })).await;
            rig.launch().await;
            assert!(rig.unit.trial.is_some() && rig.unit.held.is_some());
            assert!(rig.world.kernel.visible_for(ID, &old, card.clone(), true).is_none());
            rig.unit.hear(late).await;
            assert!(receipt.await.is_err());
            assert_eq!(rig.unit.visible, [page.clone()].into());
            rig.batch().await;
            if reject {
                rig.next(|msg| matches!(msg, Msg::Back { .. })).await;
                rig.launch().await;
                rig.batch().await;
            } else {
                rig.next(|msg| matches!(msg, Msg::Accept { .. })).await;
            }
            assert_eq!(update.await.unwrap().is_err(), reject);
            let current = owner(&rig.world.kernel, ID);
            assert_eq!(old.same_package(&current), Some(reject));
            assert_eq!(current.status, Some(Status::Running));
            let launches = if reject { 3 } else { 2 };
            let mut shown = vec![page.clone(); launches];
            let redraws = [page.clone(), page.clone()];
            rig.effects(launches, &shown, &redraws, 1);
            let fresh = rig.post(&card);
            rig.next(|msg| matches!(msg, Msg::VisibleFor(..))).await;
            assert_eq!(fresh.await.unwrap(), Status::Running);
            rig.batch().await;
            assert_eq!(rig.unit.visible, [page, card.clone()].into());
            shown.push(card);
            rig.effects(launches, &shown, &redraws, 1);
            rig.close().await;
        }
    }
}

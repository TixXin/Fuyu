mod guards;
mod timing;

use std::sync::Mutex;

use super::*;
use crate::{
    Hears, Kernel, Launch, Launching, Options, Runner, Running,
    fake::{FakeRunner, Fakes, quick},
};

#[derive(Default)]
struct Counts {
    calls: AtomicUsize,
    polls: AtomicUsize,
    stopped: Arc<AtomicUsize>,
}

struct ObservedCopy {
    copy: Arc<dyn Running>,
    stopped: Arc<AtomicUsize>,
}

impl Running for ObservedCopy {
    fn turn(&self, messages: u32, batch: Vec<u8>) {
        self.copy.turn(messages, batch);
    }

    fn stop(&self) {
        self.copy.stop();
    }

    fn stopped(&self) -> fuyu_api::BoxFuture<'_, ()> {
        Box::pin(async move {
            self.copy.stopped().await;
            self.stopped.fetch_add(1, SeqCst);
        })
    }
}

struct Observed {
    runner: FakeRunner,
    before_return: Mutex<Option<fuyu_api::BoxFuture<'static, ()>>>,
    main: Counts,
    other: Counts,
}

impl Observed {
    fn counts(&self, id: &str) -> &Counts {
        match id {
            ID => &self.main,
            OTHER => &self.other,
            _ => panic!("unexpected plugin {id}"),
        }
    }

    fn expect(&self, world: &World, id: &str, calls: usize, polls: usize, starts: usize, stopped: usize) {
        let counts = self.counts(id);
        assert_eq!(counts.calls.load(SeqCst), calls, "{id} launch");
        assert_eq!(counts.polls.load(SeqCst), polls, "{id} first poll");
        assert_eq!(world.heard(id, "\"start\""), starts, "{id} start");
        assert_eq!(counts.stopped.load(SeqCst), stopped, "{id} stopped");
    }
}

impl Runner for Observed {
    fn available(&self, runtime: PluginRuntime) -> bool {
        self.runner.available(runtime)
    }

    fn launch(&self, launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        let counts = self.counts(&launch.plugin);
        counts.calls.fetch_add(1, SeqCst);
        let request = self.runner.launch(launch, hears);
        Box::pin(async move {
            counts.polls.fetch_add(1, SeqCst);
            let copy = request.await?;
            let pending = lock(&self.before_return).take();
            if let Some(wait) = pending {
                wait.await;
            }
            Ok(Arc::new(ObservedCopy { copy, stopped: counts.stopped.clone() }) as Arc<dyn Running>)
        })
    }

    fn wait_stopped<'a>(&'a self, plugin: &'a str) -> fuyu_api::BoxFuture<'a, ()> {
        self.runner.wait_stopped(plugin)
    }
}

async fn start(runtime: PluginRuntime) -> (Rig, Arc<Observed>) {
    let home = Arc::new(tempfile::tempdir().unwrap());
    let fakes = Arc::new(Fakes::default());
    let runner = Arc::new(Observed {
        runner: FakeRunner(fakes.clone()),
        before_return: Mutex::default(),
        main: Counts::default(),
        other: Counts::default(),
    });
    let news = Arc::new(Mutex::new(Vec::new()));
    let hears = news.clone();
    let kernel = Arc::new(Kernel::new(Options {
        home: home.path().join("plugins"),
        runner: runner.clone(),
        tells: Arc::new(move |news| lock(&hears).push(news)),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 480),
        fallback: Default::default(),
        limits: quick(),
        runtime: tokio::runtime::Handle::current(),
    }));
    let rig = Rig::with_world(World { home, fakes, news, kernel }, runtime).await;
    runner.expect(&rig.world, ID, 1, 1, 1, 0);
    assert!(rig.unit.faults.is_empty());
    assert!(!lock(&rig.unit.shared.systems).pending(ID));
    (rig, runner)
}

fn loss(running: bool) -> Ending {
    Ending::ProcessLost { running, alone: false }
}

async fn next(unit: &mut Unit, rx: &mut mpsc::UnboundedReceiver<Msg>) {
    let msg = receive(rx).await;
    unit.hear(msg).await;
    unit.tick().await;
    unit.pump();
}

impl Rig {
    async fn lost(&mut self, running: bool) {
        self.world.fakes.end(ID, &loss(running));
        next(&mut self.unit, &mut self.rx).await;
        assert!(self.unit.faults.is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn disabled_during_stop_before_off_is_processed_only_restarts_on_enable() {
    for runtime in [Rust, Node] {
        for running in [false, true] {
            let (mut rig, seen) = start(runtime).await;
            let (stopping, stopped) = oneshot::channel();
            let (resume, wait) = oneshot::channel();
            *lock(&rig.world.fakes.stopping) = Some(Box::pin(async move {
                stopping.send(()).unwrap();
                wait.await.unwrap();
            }));
            rig.world.fakes.end(ID, &loss(running));
            let ended = receive(&mut rig.rx).await;
            assert!(matches!(ended, Msg::Ended { run: 1, .. }));
            let save = async {
                stopped.await.unwrap();
                let pending = pending_disable(&rig.world, &mut rig.rx).await;
                seen.expect(&rig.world, ID, 1, 1, 1, 1);
                resume.send(()).unwrap();
                pending
            };
            let ((), (off, receipt)) = tokio::join!(rig.unit.hear(ended), save);
            rig.unit.tick().await;
            rig.no_restart();
            rig.counts(2, 1, 1, 0);
            assert!(!lock(&rig.unit.shared.systems).pending(ID));
            assert!(rig.unit.faults.is_empty());
            seen.expect(&rig.world, ID, 1, 1, 1, 1);
            rig.unit.hear(off).await;
            assert_eq!(receipt.await.unwrap(), Ok(Disabled));
            rig.choice(Some(Why::User), false);
            rig.enable(Enable).await;
            seen.expect(&rig.world, ID, 2, 2, 2, 1);
            rig.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn saved_disable_in_preparation_blocks_even_the_launch_call() {
    for runtime in [Rust, Node] {
        let (mut rig, seen) = start(runtime).await;
        rig.disable_during_verification();
        rig.lost(false).await;
        assert_eq!(rig.unit.run, 3);
        next(&mut rig.unit, &mut rig.rx).await;
        rig.no_restart();
        rig.choice(Some(Why::User), false);
        seen.expect(&rig.world, ID, 1, 1, 1, 1);
        let (done, receipt) = oneshot::channel();
        rig.unit.hear(Msg::Off { why: Some(Why::User), done }).await;
        assert_eq!(receipt.await.unwrap(), Ok(()));
        rig.counts(4, 1, 1, 1);
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn failed_save_and_shared_losses_leave_the_fault_budget_intact() {
    for runtime in [Rust, Node] {
        let (mut rig, seen) = start(runtime).await;
        let original = switch(&rig.world, ID);
        let path = rig.world.inside("roster.json");
        let backup = rig.world.inside("original.json");
        fs::rename(&path, &backup).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(rig.world.kernel.apply_plugin_switch(&original, Disable).await, Err(SwitchError::SaveFailed));
        assert!(rig.rx.is_empty());
        fs::remove_dir(&path).unwrap();
        fs::rename(backup, path).unwrap();
        for (index, running) in [false, true].into_iter().enumerate() {
            rig.lost(running).await;
            rig.finish_launch().await;
            let total = index + 2;
            seen.expect(&rig.world, ID, total, total, total, total - 1);
            assert_eq!(switch(&rig.world, ID), original);
        }
        for fault in 1..=3 {
            rig.world.fakes.end(ID, &Ending::ProcessLost { running: true, alone: true });
            next(&mut rig.unit, &mut rig.rx).await;
            assert_eq!(rig.unit.faults.len(), fault);
            if fault == 2 {
                assert_eq!(rig.unit.next_deadline(), Some(Instant::now() + SECOND));
                advance(SECOND).await;
                rig.unit.tick().await;
            }
            if fault < 3 {
                rig.finish_launch().await;
            }
        }
        rig.no_restart();
        assert!(matches!(saved(&rig.world, ID), Some(Why::Faults { .. })));
        seen.expect(&rig.world, ID, 5, 5, 5, 5);
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn two_seats_lose_the_same_process_only_the_enabled_one_recovers() {
    for runtime in [Rust, Node] {
        let (mut rig, seen) = start(runtime).await;
        let (mut other, mut rx) = controlled(&rig.world, OTHER);
        install_as(&rig.world, runtime, OTHER).await;
        for _ in 0..3 {
            next(&mut other, &mut rx).await;
        }
        assert!(other.open());
        seen.expect(&rig.world, OTHER, 1, 1, 1, 0);
        rig.world.fakes.end(ID, &loss(false));
        rig.world.fakes.end(OTHER, &loss(true));
        let ended = receive(&mut rig.rx).await;
        assert!(matches!(ended, Msg::Ended { run: 1, .. }));
        let (off, receipt) = rig.disable().await;
        rig.unit.hear(ended).await;
        rig.no_restart();
        rig.unit.hear(off).await;
        assert_eq!(receipt.await.unwrap(), Ok(Disabled));
        for _ in 0..3 {
            next(&mut other, &mut rx).await;
        }
        assert!(other.open() && other.faults.is_empty() && rig.unit.faults.is_empty());
        seen.expect(&rig.world, ID, 1, 1, 1, 1);
        seen.expect(&rig.world, OTHER, 2, 2, 2, 1);
        other.end_run(false).await;
        drop((other, rx));
        rig.close().await;
    }
}

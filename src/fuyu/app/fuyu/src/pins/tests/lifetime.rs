use std::{
    collections::BTreeSet,
    rc::Rc,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use app_kernel::{
    Ending, Fault, Hears, Kernel, Launch, Launching, Limits, Options, Patience, Runner, Running,
    Status, Which, Why,
};
use app_system_base::test_dir::TestDir;
use futures::{StreamExt, channel::mpsc::UnboundedReceiver};
use fuyu_api::{Inbound, Outbound, Ready, raw, read_batch};
use gpui::TestAppContext;

use super::{
    super::{Order, desk::hear, serve, wire},
    Bench, bench, drawn, wanted,
};

const PLUGIN: &str = "@a/pins";

#[derive(Default)]
struct Scripted {
    shows: AtomicUsize,
    launches: AtomicUsize,
    ears: Mutex<Option<Arc<dyn Hears>>>,
}

impl Scripted {
    fn crash(&self) {
        let ears = self.ears.lock().unwrap_or_else(PoisonError::into_inner);
        ears.as_ref().expect("running").ended(Ending::Fault {
            fault: Fault::Code,
            detail: "boom".into(),
        });
    }
}

struct Scripting {
    plugin: Arc<Scripted>,
    ears: Arc<dyn Hears>,
}

impl Running for Scripting {
    fn turn(&self, _messages: u32, batch: Vec<u8>) {
        let mut said = Vec::new();
        for message in read_batch::<Inbound>(&batch).into_iter().flatten() {
            match message {
                Inbound::Start(start) => {
                    if self.plugin.shows.fetch_add(1, Ordering::SeqCst) == 0 {
                        said.push(Outbound::Call {
                            id: 1,
                            service: "pin-window/v1".into(),
                            method: "show".into(),
                            body: raw(&wanted("one", "shot.png")).expect("written"),
                            budget_ms: 20_000,
                            during: None,
                        });
                    }
                    let ready = Ready::new(Vec::new());
                    said.push(Outbound::Done {
                        id: start.id,
                        body: raw(&ready).expect("written"),
                    });
                }
                Inbound::Stop { id } => said.push(Outbound::Done {
                    id,
                    body: raw(&()).expect("written"),
                }),
                _ => {}
            }
        }
        self.ears
            .answer(serde_json::to_vec(&said).expect("written"), true);
    }

    fn stop(&self) {}
}

struct Fake(Arc<Scripted>);

impl Runner for Fake {
    fn launch(&self, _launch: Launch, ears: Arc<dyn Hears>) -> Launching<'_> {
        self.0.launches.fetch_add(1, Ordering::SeqCst);
        *self.0.ears.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&ears));
        let plugin = Arc::clone(&self.0);
        Box::pin(async move { Ok(Arc::new(Scripting { plugin, ears }) as Arc<dyn Running>) })
    }
}

struct World<'a> {
    bench: Bench<'a>,
    orders: UnboundedReceiver<Order>,
    kernel: Kernel,
    plugin: Arc<Scripted>,
    runtime: tokio::runtime::Runtime,
    _home: TestDir,
}

fn pinned<'a>(limits: Limits, cx: &'a mut TestAppContext) -> World<'a> {
    cx.executor().allow_parking();
    let bench = bench(cx);
    let home = TestDir::new("pins-lifetime");
    let data = home.path().join("data");
    drawn(&data.join(PLUGIN).join("shot.png"), 40, 30);
    let made = home.path().join("made");
    std::fs::create_dir_all(&made).expect("a folder");
    let manifest = format!(
        "id = \"{PLUGIN}\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\nicon = \"i.svg\"\nuses = [\"pin-window/v1\"]\n[title]\nzh = \"甲\"\nen = \"A\"\n[summary]\nzh = \"甲\"\nen = \"A\"\n"
    );
    std::fs::write(made.join("plugin.toml"), manifest).expect("written");
    std::fs::write(made.join("plugin.wasm"), "scripted").expect("written");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let plugin = Arc::<Scripted>::default();
    let kernel = Kernel::new(Options {
        home: home.path().join("plugins"),
        runner: Arc::new(Fake(Arc::clone(&plugin))),
        tells: Arc::new(|_| {}),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 480),
        fallback: BTreeSet::new(),
        limits,
        runtime: runtime.handle().clone(),
    });
    let (pins, inbox) = wire();
    serve(
        &kernel,
        pins,
        Arc::new(move |plugin: &str| data.join(plugin)),
    )
    .expect("served");
    runtime.block_on(async {
        kernel.start(Which::All).await;
        kernel
            .install(made, false, Patience::User)
            .await
            .expect("installed");
    });
    let mut world = World {
        bench,
        orders: inbox.orders,
        kernel,
        plugin,
        runtime,
        _home: home,
    };
    world.obey();
    assert_eq!(world.bench.windows(), 1);
    world.wait_for(Status::Running);
    world
}

impl World<'_> {
    fn obey(&mut self) {
        let order = self
            .runtime
            .block_on(async {
                tokio::time::timeout(Duration::from_secs(10), self.orders.next()).await
            })
            .expect("an order in time")
            .expect("an order");
        let desk = Rc::clone(&self.bench.desk);
        self.bench.cx.update(|cx| {
            cx.spawn(async move |cx| hear(&desk, order, cx).await)
                .detach()
        });
        self.bench.cx.run_until_parked();
    }

    fn quiet(&mut self) -> bool {
        self.runtime
            .block_on(async { tokio::time::sleep(Duration::from_millis(100)).await });
        self.orders.try_recv().is_err()
    }

    fn until(&self, what: &str, ready: impl Fn(&Self) -> bool) {
        for _ in 0..2_000 {
            if ready(self) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("never {what}: {:?}", self.kernel.status(PLUGIN));
    }

    fn wait_for(&self, status: Status) {
        self.until("there", |world| {
            world.kernel.status(PLUGIN) == Some(status.clone())
        });
    }
}

#[gpui::test]
fn turning_the_plugin_off_closes_its_windows(cx: &mut TestAppContext) {
    let mut world = pinned(Limits::default(), cx);
    world
        .runtime
        .block_on(world.kernel.turn_off(PLUGIN, Why::User))
        .expect("off");
    world.obey();
    assert_eq!(world.bench.windows(), 0);
}

#[gpui::test]
fn removing_the_plugin_closes_its_windows(cx: &mut TestAppContext) {
    let mut world = pinned(Limits::default(), cx);
    world
        .runtime
        .block_on(world.kernel.uninstall(PLUGIN, false))
        .expect("removed");
    world.obey();
    assert_eq!(world.bench.windows(), 0);
}

#[gpui::test]
fn a_crash_it_is_started_again_from_keeps_the_windows_and_the_third_closes_them(
    cx: &mut TestAppContext,
) {
    let mut world = pinned(Limits::default(), cx);
    for launch in 2..=3 {
        world.plugin.crash();
        world.until("started again", |world| {
            world.plugin.launches.load(Ordering::SeqCst) == launch
                && world.kernel.status(PLUGIN) == Some(Status::Running)
        });
        assert!(world.quiet());
        assert_eq!(world.bench.windows(), 1);
    }
    world.plugin.crash();
    world.obey();
    assert_eq!(world.bench.windows(), 0);
    world.until("turned off", |world| {
        matches!(
            world.kernel.status(PLUGIN),
            Some(Status::Off {
                why: Some(Why::Faults { .. })
            })
        )
    });
}

#[gpui::test]
fn a_plugin_stopped_for_being_idle_keeps_its_windows(cx: &mut TestAppContext) {
    let limits = Limits {
        idle: Duration::from_millis(200),
        ..Limits::default()
    };
    let mut world = pinned(limits, cx);
    world.wait_for(Status::Idle);
    assert!(world.quiet());
    assert_eq!(world.bench.windows(), 1);
}

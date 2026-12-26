#[path = "node/kernel.rs"]
mod node;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use app_kernel::{Kernel, Limits, News, Options, Patience, Runner, Status, Which, Why};
use app_sandbox::Sandbox;
use fuyu_api::{Frame, Point, Surface, UserAct};

const PROCESS: &str = env!("CARGO_BIN_EXE_app-sandbox-process");

fn code(second_turn: &str) -> String {
    let ready = r#"[{\"done\":{\"id\":1,\"body\":{\"serves\":[]}}}]"#;
    let length = ready.replace('\\', "").len();
    format!(
        r#"(module
  (import "wasi_snapshot_preview1" "poll_oneoff" (func $poll (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 2)
  (global $turns (mut i32) (i32.const 0))
  (data (i32.const 16) "{ready}")
  (data (i32.const 512) "[]")
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param i32) (result i64)
    (if (global.get $turns) (then {second_turn} (return (i64.or (i64.shl (i64.const 512) (i64.const 32)) (i64.const 2)))))
    (global.set $turns (i32.const 1))
    (i64.or (i64.shl (i64.const 16) (i64.const 32)) (i64.const {length}))))"#
    )
}

struct World {
    home: tempfile::TempDir,
    sandbox: Arc<Sandbox>,
    kernel: Kernel,
    news: Arc<Mutex<Vec<String>>>,
}

impl World {
    async fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let sandbox = Arc::new(Sandbox::new(app_sandbox::Options {
            program: PROCESS.into(),
            args: Vec::new(),
            reopen: None,
            note: Arc::new(|line| eprintln!("{line}")),
        }));
        let news: Arc<Mutex<Vec<String>>> = Arc::default();
        let hears = Arc::clone(&news);
        let runner: Arc<dyn Runner> = sandbox.clone();
        let kernel = Kernel::new(Options {
            home: home.path().join("plugins"),
            runner,
            tells: Arc::new(move |news: News| hears.lock().unwrap().push(format!("{news:?}"))),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 480),
            fallback: Default::default(),
            limits: Limits {
                unopened: Duration::from_secs(600),
                start: Duration::from_secs(60),
                ..Limits::default()
            },
            runtime: tokio::runtime::Handle::current(),
        });
        kernel.start(Which::All).await;
        Self {
            home,
            sandbox,
            kernel,
            news,
        }
    }

    async fn install(
        &self,
        id: &str,
        version: &str,
        second_turn: &str,
        official: bool,
    ) -> Result<Arc<str>, String> {
        let folder = self.home.path().join(id.replace('/', "-")).join(version);
        std::fs::create_dir_all(&folder).unwrap();
        let words = "{ zh = \"甲\", en = \"A\" }";
        let manifest = format!(
            "id = \"{id}\"\nversion = \"{version}\"\nlicense = \"MIT\"\nicon = \"i.svg\"\ntitle = {words}\nsummary = {words}\n"
        );
        std::fs::write(folder.join("plugin.toml"), manifest).unwrap();
        std::fs::write(folder.join("plugin.wasm"), code(second_turn)).unwrap();
        self.kernel.install(folder, official, Patience::User).await
    }

    async fn until(&self, what: &str, ready: impl Fn(&Self) -> bool) {
        for _ in 0..1500 {
            if ready(self) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{what}: {:#?}", self.news.lock().unwrap());
    }

    async fn up(&self, id: &str) {
        self.until(id, |world| world.kernel.status(id) == Some(Status::Running))
            .await;
    }

    fn poke(&self, id: &str) {
        self.kernel.act(id, Surface::page("p"), UserAct::default());
    }

    fn starts(&self, id: &str) -> usize {
        let line = format!("Status {{ plugin: \"{id}\", status: Running }}");
        self.news
            .lock()
            .unwrap()
            .iter()
            .filter(|news| **news == line)
            .count()
    }

    async fn close(self) {
        self.kernel.close().await;
        self.sandbox.close();
    }
}

const OVERSLEEPS: &str = "
    (i64.store (i32.const 88) (i64.const 6000000000))
    (i32.store (i32.const 80) (i32.const 1))
    (drop (call $poll (i32.const 64) (i32.const 128) (i32.const 1) (i32.const 192)))";

#[tokio::test(flavor = "multi_thread")]
async fn an_endless_plugin_is_stopped_three_times_and_then_stays_off() {
    stops_three_times("(loop $again (br $again))").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_that_oversleeps_is_stopped_three_times_and_then_stays_off() {
    let world = stops_three_times(OVERSLEEPS).await;
    let news = world.lock().unwrap();
    let told = |line: &&String| line.contains("it asked to sleep for 6000 ms in one turn");
    assert!(news.iter().filter(told).count() >= 3);
}

async fn stops_three_times(turn: &str) -> Arc<Mutex<Vec<String>>> {
    let world = World::new().await;
    world
        .install("@a/endless", "1.0.0", turn, false)
        .await
        .unwrap();
    world.install("@a/calm", "1.0.0", "", false).await.unwrap();
    for round in 1..=3 {
        world
            .until("up again", |world| world.starts("@a/endless") == round)
            .await;
        world.poke("@a/endless");
    }
    let off = |world: &World| {
        matches!(
            world.kernel.status("@a/endless"),
            Some(Status::Off {
                why: Some(Why::Faults { .. })
            })
        )
    };
    world.until("off", off).await;
    assert_eq!(world.kernel.status("@a/calm"), Some(Status::Running));
    assert_eq!(world.starts("@a/calm"), 1);
    let news = Arc::clone(&world.news);
    world.close().await;
    news
}

#[tokio::test(flavor = "multi_thread")]
async fn when_a_process_dies_its_plugins_come_back_and_the_official_ones_never_notice() {
    let world = World::new().await;
    world.install("@a/one", "1.0.0", "", false).await.unwrap();
    world.install("@a/two", "1.0.0", "", false).await.unwrap();
    world
        .install("@b/official", "1.0.0", "", true)
        .await
        .unwrap();
    for id in ["@a/one", "@a/two", "@b/official"] {
        world.up(id).await;
    }
    world.sandbox.kill_all();
    world
        .until("all back", |world| {
            world.starts("@a/one") == 2 && world.starts("@a/two") == 2
        })
        .await;
    world.up("@b/official").await;
    world.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn turning_off_waits_for_a_timed_out_guest_to_leave() {
    let world = World::new().await;
    let sleepy = OVERSLEEPS.replace("6000000000", "4000000000");
    world.install("@a/slow", "1.0.0", &sleepy, false).await.unwrap();
    world.up("@a/slow").await;
    world.kernel.turn_off("@a/slow", Why::User).await.unwrap();
    assert!(world.news.lock().unwrap().iter().any(|line| line.contains("did not stop in time")));
    assert_eq!(world.sandbox.left_behind(), 0);
    world.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_real_plugin_is_replaced_and_taken_away() {
    let world = World::new().await;
    world.install("@a/one", "1.0.0", "", false).await.unwrap();
    world.up("@a/one").await;
    let error = world
        .install(
            "@a/one",
            "2.0.0",
            "unreachable)(func (export \"broken\")",
            false,
        )
        .await;
    assert!(error.is_err());
    assert_eq!(world.kernel.plugins()[0].version, "1.0.0");
    world.up("@a/one").await;
    world.install("@a/one", "3.0.0", "", false).await.unwrap();
    assert_eq!(world.kernel.plugins()[0].version, "3.0.0");
    assert_eq!(world.kernel.status("@a/one"), Some(Status::Running));
    world.kernel.uninstall("@a/one", false).await.unwrap();
    assert_eq!(world.sandbox.left_behind(), 0);
    for folder in ["data", "kept", "snapshots"] {
        assert!(
            !world
                .home
                .path()
                .join("plugins")
                .join(folder)
                .join("@a")
                .join("one")
                .exists()
        );
    }
    world.close().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a built plugin: set FUYU_PACKAGE to its folder"]
async fn a_built_plugin_starts_draws_its_page_and_goes() {
    let folder = PathBuf::from(std::env::var_os("FUYU_PACKAGE").expect("FUYU_PACKAGE is not set"));
    let world = World::new().await;
    let id = world
        .kernel
        .install(folder.clone(), true, Patience::User)
        .await
        .unwrap();
    world.up(&id).await;
    let manifest = world.kernel.plugins()[0].manifest.clone().unwrap();
    for entry in manifest
        .points
        .iter()
        .filter(|entry| entry.kind == Point::IslandPage)
    {
        let frame = Frame {
            width: 360,
            height: 420,
            dark: true,
        };
        let page = world
            .kernel
            .render(&id, Surface::page(&entry.id), frame)
            .await
            .unwrap();
        println!("{} draws {} bytes", entry.id, page.len());
        assert!(page.len() > 2);
    }
    assert_eq!(
        *world
            .kernel
            .install(folder, true, Patience::User)
            .await
            .unwrap(),
        *id
    );
    assert_eq!(world.kernel.status(&id), Some(Status::Running));
    world.kernel.uninstall(&id, false).await.unwrap();
    for news in world.news.lock().unwrap().iter() {
        println!("{news}");
    }
    world.close().await;
}

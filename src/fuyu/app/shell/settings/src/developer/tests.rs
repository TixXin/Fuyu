use std::fs;

use app_kernel::{Hears, Launch, Launching, Options, Runner};

use super::*;
use crate::{Desk, Source as _};

const TIMER: &str = "@me/timer";
const CLOCK: &str = "@fuyu/clock";

struct Host;

impl Runner for Host {
    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        Box::pin(std::future::pending())
    }
}

struct World {
    home: tempfile::TempDir,
    kernel: Arc<Kernel>,
    desk: Desk,
}

impl World {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("engine"),
            runner: Arc::new(Host),
            tells: Arc::new(|_| {}),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Default::default(),
            runtime: tokio::runtime::Handle::current(),
        }));
        let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
        desk.ready(Arc::clone(&kernel));
        Self { home, kernel, desk }
    }

    fn package(&self, folder: &str, id: &str, version: &str) -> PathBuf {
        let folder = self.home.path().join(folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("plugin.wasm"), b"unused").unwrap();
        let manifest = format!(r#"
id = "{id}"
version = "{version}"
license = "MIT"
icon = "clock"
start_if = "setting:place"
settings = [{{ key = "place", kind = "folder", title = {{ zh = "目录", en = "Folder" }}, default = "" }}]
title = {{ zh = "钟", en = "Clock" }}
summary = {{ zh = "", en = "" }}
"#);
        fs::write(folder.join(MANIFEST), manifest).unwrap();
        folder
    }

    fn developer(&self) -> Developer {
        self.desk.developer().unwrap()
    }

    fn now(&self) -> Developing {
        self.desk.facts().developing
    }

    fn version(&self, id: &str) -> Option<String> {
        self.kernel.plugins().into_iter().find(|plugin| *plugin.id == *id).map(|plugin| plugin.version)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_folder_is_a_plugin_or_holds_several_and_source_is_told_apart() {
    let world = World::new();
    let one = world.package("built/timer", TIMER, "1.0.0");
    let two = world.package("built/clock", CLOCK, "1.0.0");
    assert_eq!(packages_in(&one), Ok(vec![one.clone()]));
    assert_eq!(packages_in(&world.home.path().join("built")), Ok(vec![two, one]));
    let source = world.home.path().join("source");
    fs::create_dir_all(&source).unwrap();
    assert_eq!(packages_in(&source), Err(NoPackage::Missing));
    fs::write(source.join("Cargo.toml"), "").unwrap();
    assert_eq!(packages_in(&source), Err(NoPackage::Source));
    let loaded = world.developer().load(world.home.path().join("built")).await.unwrap();
    assert_eq!((loaded.done.len(), loaded.clashes, loaded.failed.len()), (2, 0, 0));
    assert!(world.now().has(TIMER) && world.now().has(CLOCK));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn an_installed_plugin_is_replaced_only_when_the_user_says_so() {
    let world = World::new();
    let installed = world.package("old", TIMER, "1.0.0");
    world.kernel.install(installed, false, Patience::User).await.unwrap();
    let mine = world.package("mine", TIMER, "2.0.0");
    let developer = world.developer();
    for is_new in [true, false] {
        let taken = developer.take(&Package::read(&mine).unwrap(), false).await;
        assert_eq!(taken, Ok(Taken::Clashes { is_new }));
    }
    assert_eq!(world.version(TIMER).as_deref(), Some("1.0.0"));
    let old = world.now().clashes.remove(0);
    let newer = world.package("newer", TIMER, "1.1.0");
    world.kernel.install(newer, false, Patience::User).await.unwrap();
    assert_eq!(developer.replace(&old).await, Err(CHANGED.to_owned()));
    let clash = world.now().clashes.remove(0);
    assert_eq!((clash.was.version.as_str(), clash.version.as_str()), ("1.1.0", "2.0.0"));
    developer.replace(&clash).await.unwrap();
    assert_eq!(world.version(TIMER).as_deref(), Some("2.0.0"));
    let now = world.now();
    assert!(now.has(TIMER) && now.clashes.is_empty() && now.local[0].failure.is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn turning_the_mode_off_stops_what_was_on_and_on_again_brings_back_only_that() {
    let world = World::new();
    let developer = world.developer();
    assert!(!developer.is_on());
    developer.set_on(true).await.unwrap();
    for (folder, id) in [("timer", TIMER), ("clock", CLOCK)] {
        developer.load(world.package(folder, id, "1.0.0")).await.unwrap();
    }
    world.kernel.turn_off(CLOCK, Why::User).await.unwrap();
    let on = || world.now().local.into_iter().filter(|local| local.is_on).map(|local| local.id).collect::<Vec<_>>();
    assert_eq!(on(), [TIMER]);
    for _ in 0..2 {
        developer.set_on(false).await.unwrap();
        assert!(!developer.is_on() && on().is_empty());
    }
    assert_eq!(world.now().local.len(), 2);
    developer.set_on(true).await.unwrap();
    assert!(developer.is_on());
    assert_eq!(on(), [TIMER]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_failed_build_is_kept_until_the_next_good_one_and_removing_leaves_the_source() {
    let world = World::new();
    let developer = world.developer();
    let folder = world.package("timer", TIMER, "1.0.0");
    developer.load(folder.clone()).await.unwrap();
    developer.built(TIMER, "missing semicolon");
    let shown = world.now().local.remove(0);
    assert_eq!(shown.failure.as_deref(), Some("missing semicolon"));
    developer.reload(&shown).await.unwrap();
    assert_eq!(world.now().local[0].failure, None);
    developer.remove(&shown).await.unwrap();
    assert!(world.now().local.is_empty() && folder.join(MANIFEST).is_file());
    assert_eq!(developer.remove(&shown).await, Err(CHANGED.to_owned()));
}

#[test]
fn the_command_names_the_tool_beside_the_program() {
    let folder = tempfile::tempdir().unwrap();
    let inside = folder.path().join("Fuyu Next.app").join("Contents").join("MacOS");
    fs::create_dir_all(&inside).unwrap();
    let program = inside.join("fuyu-next");
    assert_eq!(command(&program)[0], "fuyu plugin dev ");
    let ending = std::env::consts::EXE_SUFFIX;
    fs::create_dir(inside.join("bin")).unwrap();
    for tool in [inside.join("bin").join(format!("fuyu{ending}")), inside.join(format!("fuyu-cli{ending}"))] {
        fs::write(&tool, "").unwrap();
        let [before, after] = command(&program);
        assert!(before.ends_with(&format!("\"{}\" plugin dev ", tool.display())), "{before}");
        assert_eq!(after, format!(" --app \"{}\"", folder.path().join("Fuyu Next.app").display()));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn what_the_user_loads_is_turned_on_but_a_rebuild_leaves_it_off() {
    let world = World::new();
    let developer = world.developer();
    let installed = world.package("old", TIMER, "1.0.0");
    world.kernel.install_off(installed, false, Patience::User).await.unwrap();
    let mine = world.package("mine", TIMER, "2.0.0");
    developer.load(mine.clone()).await.unwrap();
    let clash = world.now().clashes.remove(0);
    developer.replace(&clash).await.unwrap();
    assert!(world.now().local[0].is_on);
    world.kernel.turn_off(TIMER, Why::User).await.unwrap();
    assert_eq!(developer.take(&Package::read(&mine).unwrap(), false).await, Ok(Taken::Loaded));
    assert!(!world.now().local[0].is_on);
    developer.load(mine).await.unwrap();
    assert!(world.now().local[0].is_on);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn the_list_is_steady_and_tells_when_each_was_loaded_last() {
    let world = World::new();
    let developer = world.developer();
    for (folder, id) in [("timer", TIMER), ("clock", CLOCK)] {
        developer.load(world.package(folder, id, "1.0.0")).await.unwrap();
    }
    let before = world.now().local;
    assert_eq!(before.iter().map(|local| local.id.as_str()).collect::<Vec<_>>(), [CLOCK, TIMER]);
    tokio::time::sleep(std::time::Duration::from_secs(1) / 32).await;
    developer.reload(&before[1]).await.unwrap();
    let after = world.now().local;
    assert!(after[1].loaded_at > before[1].loaded_at && after[0].loaded_at == before[0].loaded_at);
}

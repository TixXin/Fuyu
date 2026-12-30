mod fake;

use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use app_kernel::{Ctx, Limits, News, Patience, Status, Which, Why};
use fake::{Heard, World, crash, files_below, lock, plain, quiet};
use fuyu_api::{Failure, Inbound, Outbound, PluginRuntime, Point, Surface, UserAct};
use serde_json::json;

const COUNT: &str = "provides = [\"count/v1\"]\ncache = [\"cache/\"]";
const PAGE: &str = "provides = [\"count/v1\"]\npoints = [{ kind = \"island.page/v2\", id = \"p\", title = { zh = \"页\", en = \"P\" } }]";

fn counter(name: &'static str) -> fake::Act {
    plain(&["count/v1"], move |message, out| {
        if let Inbound::Call { id, method, .. } = message {
            match method.as_str() {
                "never" => {}
                "crash" => return crash(),
                _ => {
                    let now = out.state.as_u64().unwrap_or(0) + 1;
                    out.keep(json!(now));
                    out.done(*id, json!([name, now]));
                }
            }
        }
        Ok(())
    })
}

async fn world(limits: Limits) -> World {
    let world = World::with(limits);
    world.fakes.script("old", || counter("old"));
    world.fakes.script("new", || counter("new"));
    world.install("@a/count", "old", COUNT).await;
    assert_eq!(add(&world).await, json!(["old", 1]));
    let data = world.inside("data/@a/count");
    fs::write(data.join("todos.db"), "one").unwrap();
    fs::create_dir(data.join("cache")).unwrap();
    fs::write(data.join("cache").join("big"), "big").unwrap();
    world
}

async fn add(world: &World) -> serde_json::Value {
    world.call("count/v1", "add", json!(1)).await.unwrap()
}

async fn update(
    world: &World,
    version: &str,
    script: &str,
    more: &str,
) -> Result<Arc<str>, String> {
    let folder = world.package("@a/count", version, script, more);
    world.kernel.install(folder, false, Patience::User).await
}

fn version(world: &World) -> String {
    world.kernel.plugins()[0].version.clone()
}

fn todos(world: &World) -> String {
    fs::read_to_string(world.inside("data/@a/count/todos.db")).unwrap()
}

#[tokio::test(start_paused = true)]
async fn node_requires_its_own_entry_and_waits_for_a_runtime_without_retrying() {
    let world = World::new();
    let id = "@a/count";
    let package = world.package(id, "1.0.0", "old", "runtime = \"python\"");
    let why = world.kernel.install(package, false, Patience::User).await.unwrap_err();
    assert!(why.contains("runtime") && why.contains("python"));
    assert!(world.kernel.plugins().is_empty());

    let more = r#"runtime = "node"
provides = ["count/v1"]
commands = [{ id = "go", title = { zh = "走", en = "Go" } }]"#;
    let folder = world.package(id, "1.0.0", "old", more);
    let wasm = folder.join("plugin.wasm");
    let module = folder.join("plugin.mjs");
    assert!(app_kernel::Package::read(&folder).is_err());
    assert!(world.kernel.install(folder.clone(), false, Patience::User).await.is_err());
    assert!(world.kernel.plugins().is_empty());
    fs::remove_file(&wasm).unwrap();
    assert!(app_kernel::Package::read(&folder).unwrap_err().contains("plugin.mjs"));
    fs::write(&wasm, "old").unwrap();
    fs::write(&module, "old").unwrap();
    assert!(app_kernel::Package::read(&folder).is_err());
    fs::remove_file(&wasm).unwrap();
    assert_eq!(app_kernel::Package::read(&folder).unwrap().code, Some(module));
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    let check = |world: &World| {
        let plugin = &world.kernel.plugins()[0];
        assert_eq!(plugin.runtime, PluginRuntime::Node);
        assert!(matches!(&plugin.status, Status::Broken { why } if why.contains("要先下载 Node")));
        assert!(world.kernel.commands().is_empty());
        assert!(!matches!(world.kernel.holder("count/v1"), app_kernel::Holder::Plugin(_)));
        assert_eq!(world.fakes.running(id), 0);
        assert_eq!(world.fakes.launches.load(std::sync::atomic::Ordering::SeqCst), 0);
    };
    check(&world);
    world.kernel.turn_off(id, Why::User).await.unwrap();
    world.kernel.turn_on(id).await.unwrap();
    check(&world);
    let world = world.again().await;
    tokio::time::advance(Duration::from_secs(120)).await;
    check(&world);
    world.fakes.script("old", || counter("node"));
    world.fakes.node.store(true, std::sync::atomic::Ordering::SeqCst);
    world.kernel.turn_on(id).await.unwrap();
    world.up(id).await;
    assert_eq!(add(&world).await, json!(["node", 1]));
}

#[tokio::test(start_paused = true)]
async fn only_declared_resources_can_omit_code_and_node_has_a_size_limit() {
    let world = World::new();
    let folder = world.package("@a/empty", "1.0.0", "old", "");
    fs::remove_file(folder.join("plugin.wasm")).unwrap();
    assert!(app_kernel::Package::read(&folder).unwrap_err().contains("plugin.wasm"));
    fs::write(folder.join("plugin.mjs"), "script").unwrap();
    assert!(app_kernel::Package::read(&folder).is_err());
    let folder = world.package("@a/large", "1.0.0", "large", "runtime = \"node\"");
    fs::remove_file(folder.join("plugin.wasm")).unwrap();
    fs::File::create(folder.join("plugin.mjs")).unwrap().set_len((5 << 20) + 1).unwrap();
    assert!(app_kernel::Package::read(&folder).unwrap_err().contains("5 MiB"));
}

#[tokio::test(start_paused = true)]
async fn changing_runtime_and_rolling_back_restores_the_correct_host() {
    let world = world(fake::quick()).await;
    let id = "@a/count";
    let folder = world.package(id, "2.0.0", "new", &format!("runtime = \"node\"\n{COUNT}"));
    fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    let error = world.kernel.install(folder.clone(), false, Patience::User).await.unwrap_err();
    assert!(error.contains(Status::NODE_UNAVAILABLE));
    world.up(id).await;
    assert_eq!(world.kernel.plugins()[0].runtime, PluginRuntime::Rust);
    world.fakes.node.store(true, std::sync::atomic::Ordering::SeqCst);
    let automatic = world.kernel.install(folder.clone(), false, Patience::Background).await;
    assert!(automatic.unwrap_err().contains("手动更新"));
    assert_eq!(world.kernel.plugins()[0].runtime, PluginRuntime::Rust);
    world.kernel.install(folder.clone(), false, Patience::User).await.unwrap();
    assert_eq!(world.kernel.plugins()[0].runtime, PluginRuntime::Node);
    assert!(world.kernel.launched().is_copy_of(id, &folder));
    assert_eq!(add(&world).await, json!(["new", 2]));
    let old = &world.kernel.snapshots(id)[0];
    assert_eq!(old.runtime, PluginRuntime::Rust);
    world.kernel.go_back_to(id, &old.name).await.unwrap();
    world.up(id).await;
    assert_eq!(world.kernel.plugins()[0].runtime, PluginRuntime::Rust);
    assert_eq!(add(&world).await, json!(["old", 2]));
}

#[tokio::test(start_paused = true)]
async fn a_new_version_goes_on_where_the_old_one_was() {
    let world = world(fake::quick()).await;
    update(&world, "2.0.0", "new", COUNT).await.unwrap();
    assert_eq!(add(&world).await, json!(["new", 2]));
    assert_eq!(
        (version(&world).as_str(), todos(&world).as_str()),
        ("2.0.0", "one")
    );
    assert!(world.inside("data/@a/count/cache/big").exists());
    let copies = world.kernel.snapshots("@a/count");
    assert_eq!((copies.len(), copies[0].version.as_str()), (1, "1.0.0"));
    let world = world.again().await;
    assert_eq!(add(&world).await, json!(["new", 3]));
}

#[tokio::test(start_paused = true)]
async fn a_new_version_that_does_not_work_leaves_everything_as_it_was() {
    let world = world(fake::quick()).await;
    let data = world.inside("data/@a/count/todos.db");
    let spoil = move |then: fn(&Inbound, &mut fake::Out) -> Heard| {
        let data = data.clone();
        move || -> fake::Act {
            let data = data.clone();
            plain(&["count/v1"], move |message, out| {
                fs::write(&data, "spoiled").unwrap();
                then(message, out)
            })
        }
    };
    world.fakes.script("dies", spoil(|_, _| crash()));
    world.fakes.script(
        "no-page",
        spoil(|message, out| {
            if let Inbound::Render { id, .. } = message {
                out.said.insert(
                    0,
                    Outbound::Failed {
                        id: *id,
                        failure: Failure::new("x", "cannot draw"),
                    },
                );
            }
            Ok(())
        }),
    );
    world.fakes.script("silent", || Box::new(|_, _| Ok(())));
    world.fakes.script("liar", quiet);
    for (script, more, why) in [
        ("dies", COUNT, "boom"),
        ("no-page", PAGE, "cannot draw"),
        ("silent", COUNT, "in time"),
        ("liar", COUNT, "count/v1"),
    ] {
        let error = update(&world, "2.0.0", script, more).await.unwrap_err();
        assert!(error.contains(why), "{script}: {error}");
        assert_eq!(
            (version(&world).as_str(), todos(&world).as_str()),
            ("1.0.0", "one"),
            "{script}"
        );
        assert_eq!(add(&world).await[0], "old", "{script}");
    }
    assert_eq!(add(&world).await, json!(["old", 6]));
    assert!(world.kernel.snapshots("@a/count").is_empty());
    assert_eq!(fs::read_dir(world.inside("packages/@a/count")).unwrap().count(), 1);
    assert_eq!(world.kernel.status("@a/count"), Some(Status::Running));
}

#[tokio::test(start_paused = true)]
async fn an_update_waits_for_calls_and_the_user_waits_ten_seconds_at_most() {
    let world = world(fake::quick()).await;
    let call = world
        .kernel
        .call("count/v1", "never", b"1".to_vec(), Duration::from_secs(60));
    let call = tokio::spawn(call);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let folder = world.package("@a/count", "2.0.0", "new", COUNT);
    let kernel = Arc::clone(&world.kernel);
    let update =
        tokio::spawn(async move { kernel.install(folder, false, Patience::Background).await });
    tokio::time::sleep(Duration::from_secs(30)).await;
    assert!(!update.is_finished() && !call.is_finished());
    assert_eq!(add(&world).await[0], "old");
    assert!(call.await.unwrap().unwrap_err().is(Failure::TIMEOUT));
    update.await.unwrap().unwrap();
    assert_eq!(add(&world).await[0], "new");

    let call = tokio::spawn(world.kernel.call(
        "count/v1",
        "never",
        b"1".to_vec(),
        Duration::from_secs(60),
    ));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let before = tokio::time::Instant::now();
    self::update(&world, "3.0.0", "old", COUNT).await.unwrap();
    assert!(
        before.elapsed() > Duration::from_secs(9) && before.elapsed() < Duration::from_secs(14)
    );
    assert!(call.await.unwrap().unwrap_err().is(Failure::PEER_GONE));
}

#[tokio::test(start_paused = true)]
async fn going_back_brings_the_data_of_that_time_with_it() {
    let world = world(fake::quick()).await;
    update(&world, "2.0.0", "new", COUNT).await.unwrap();
    add(&world).await;
    fs::write(world.inside("data/@a/count/todos.db"), "changed by 2").unwrap();
    let copy = world.kernel.snapshots("@a/count").remove(0);
    world.kernel.go_back_to("@a/count", &copy.name).await.unwrap();
    assert_eq!(
        (version(&world).as_str(), todos(&world).as_str()),
        ("1.0.0", "one")
    );
    assert_eq!(add(&world).await, json!(["old", 2]));
    let newest = world.kernel.snapshots("@a/count").remove(0);
    world.kernel.go_back_to("@a/count", &newest.name).await.unwrap();
    assert_eq!(
        (version(&world).as_str(), todos(&world).as_str()),
        ("2.0.0", "changed by 2")
    );
    assert!(world.kernel.go_back_to("@a/count", "nothing").await.is_err());
}

#[tokio::test(start_paused = true)]
async fn old_copies_are_cleared_only_when_there_are_enough_and_they_are_old() {
    let world = world(Limits {
        snapshots_for: Duration::ZERO,
        ..fake::quick()
    })
    .await;
    for number in 2..8 {
        update(&world, &format!("{number}.0.0"), "new", COUNT)
            .await
            .unwrap();
        std::thread::sleep(Duration::from_millis(3));
    }
    assert_eq!(world.kernel.snapshots("@a/count").len(), 3);
    assert_eq!(fs::read_dir(world.inside("packages/@a/count")).unwrap().count(), 4);
}

#[tokio::test(start_paused = true)]
async fn power_lost_in_the_middle_of_an_update_means_the_old_version() {
    let world = world(fake::quick()).await;
    world.fakes.script("other", || plain(&["other/v1"], |_, _| Ok(())));
    update(&world, "2.0.0", "other", "provides = [\"other/v1\"]")
        .await
        .unwrap();
    let copy = world.kernel.snapshots("@a/count").remove(0);
    world.kernel.close().await;
    let legacy = world.inside("snapshots/@a/count").join(&copy.name).join("snapshot.json");
    fs::write(legacy, serde_json::to_vec(&copy).unwrap()).unwrap();
    let roster = world.inside("roster.json");
    let mut all: serde_json::Value = serde_json::from_slice(&fs::read(&roster).unwrap()).unwrap();
    all["plugins"]["@a/count"]["updating"] = json!(copy.name);
    fs::write(&roster, all.to_string()).unwrap();
    fs::write(world.inside("data/@a/count/todos.db"), "half").unwrap();
    let world = world.again().await;
    assert_eq!(
        (version(&world).as_str(), todos(&world).as_str()),
        ("1.0.0", "one")
    );
    assert_eq!(add(&world).await, json!(["old", 2]));
    assert!(world.kernel.holders("other/v1").is_empty());
    assert_eq!(world.kernel.holders("count/v1"), ["@a/count"]);
    assert!(world.trouble("cut off"));
}

#[tokio::test(start_paused = true)]
async fn neither_version_starts_until_both_snapshot_folders_can_be_restored() {
    let world = world(fake::quick()).await;
    let id = "@a/count";
    let kept = world.inside("kept/@a");
    let parent = kept.clone();
    let live = world.inside("data/@a/count/todos.db");
    world.fakes.script("damaged", move || {
        let parent = parent.clone();
        let live = live.clone();
        plain(&["count/v1"], move |message, _| {
            if matches!(message, Inbound::Start(_)) {
                fs::write(&live, "trial").unwrap();
                fs::rename(&parent, parent.with_file_name("aside")).unwrap();
                fs::write(&parent, "blocked").unwrap();
                return crash();
            }
            Ok(())
        })
    });
    let error = update(&world, "2.0.0", "damaged", COUNT).await.unwrap_err();
    assert!(error.contains("could not be put back"), "{error}");
    let copy = world.kernel.snapshots(id).remove(0);
    let marked = |world: &World| {
        let all: serde_json::Value =
            serde_json::from_slice(&fs::read(world.inside("roster.json")).unwrap()).unwrap();
        all["plugins"][id]["updating"].clone()
    };
    let blocked = |world: &World| {
        assert_eq!(marked(world), json!(copy.name));
        assert_eq!(todos(world), "trial");
        assert!(matches!(world.kernel.status(id), Some(Status::Broken { .. })));
        assert_eq!(world.fakes.running(id), 0);
        assert_eq!(world.heard(id, "\"start\""), 2);
    };
    blocked(&world);
    assert!(world.kernel.turn_on(id).await.is_err());
    assert!(update(&world, "3.0.0", "new", COUNT).await.is_err());
    fs::remove_file(&kept).unwrap();
    fs::rename(kept.with_file_name("aside"), &kept).unwrap();
    let folder = world.inside("snapshots/@a/count").join(&copy.name);
    fs::rename(folder.join("kept"), folder.join("aside")).unwrap();
    let world = world.again().await;
    blocked(&world);
    fs::rename(folder.join("aside"), folder.join("kept")).unwrap();
    let world = world.again().await;
    assert!(marked(&world).is_null());
    assert_eq!(todos(&world), "one");
    assert_eq!(add(&world).await, json!(["old", 2]));
}

#[tokio::test(start_paused = true)]
async fn a_plugin_that_is_off_is_updated_without_starting_it() {
    let world = world(fake::quick()).await;
    world.kernel.turn_off("@a/count", Why::User).await.unwrap();
    let before = world.heard("@a/count", "\"start\"");
    update(&world, "2.0.0", "new", COUNT).await.unwrap();
    assert_eq!(world.kernel.status("@a/count"), Some(Status::Off { why: Some(Why::User) }));
    assert_eq!(world.heard("@a/count", "\"start\""), before);
    world.kernel.turn_on("@a/count").await.unwrap();
    assert_eq!(add(&world).await, json!(["new", 2]));
}

#[tokio::test(start_paused = true)]
async fn a_plugin_put_in_turned_off_runs_and_holds_no_key_until_it_is_turned_on() {
    let world = World::with(fake::quick());
    world.fakes.script("old", || counter("old"));
    let keyed = format!("{COUNT}\ncommands = [{{ id = \"go\", title = {{ zh = \"走\", en = \"Go\" }} }}]");
    let folder = world.package("@a/count", "1.0.0", "old", &keyed);
    world.kernel.install_off(folder, false, Patience::Background).await.unwrap();
    let off = Some(Status::Off { why: Some(Why::User) });
    let listed = |world: &World| world.kernel.commands().iter().filter(|one| &*one.plugin == "@a/count").count();
    assert_eq!(world.kernel.status("@a/count"), off);
    assert_eq!((world.heard("@a/count", "\"start\""), listed(&world)), (0, 0));
    let world = world.again().await;
    assert_eq!(world.kernel.status("@a/count"), off);
    assert_eq!(world.heard("@a/count", "\"start\""), 0);
    world.kernel.turn_on("@a/count").await.unwrap();
    assert_eq!(add(&world).await, json!(["old", 1]));
    assert_eq!(listed(&world), 1);
}

#[tokio::test(start_paused = true)]
async fn another_version_of_a_plugin_that_was_turned_off_for_its_faults_is_tried_again() {
    let world = world(fake::quick()).await;
    let faulty = || Why::Faults {
        detail: "boom".into(),
    };
    let off = Some(Status::Off { why: Some(faulty()) });
    world.kernel.turn_off("@a/count", faulty()).await.unwrap();
    let broken = world.package("@a/other", "2.0.0", "new", COUNT);
    fs::write(broken.join("plugin.toml"), "id = 1").unwrap();
    let refused = world.kernel.install(broken, false, Patience::User).await;
    assert!(refused.is_err());
    assert_eq!(world.kernel.status("@a/count"), off);
    update(&world, "2.0.0", "new", COUNT).await.unwrap();
    assert_eq!(add(&world).await, json!(["new", 2]));
    let world = world.again().await;
    assert_eq!(add(&world).await, json!(["new", 3]));
}

fn left(folder: &Path) -> Vec<String> {
    files_below(folder)
        .into_iter()
        .map(|path| {
            path.strip_prefix(folder)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn uninstalling_leaves_nothing_unless_the_data_is_to_be_kept() {
    let world = world(fake::quick()).await;
    update(&world, "2.0.0", "new", COUNT).await.unwrap();
    world.kernel.uninstall("@a/count", true).await.unwrap();
    assert!(world.kernel.plugins().is_empty());
    assert!(
        world
            .call("count/v1", "add", json!(1))
            .await
            .unwrap_err()
            .is(Failure::NOT_READY)
    );
    assert_eq!(todos(&world), "one");
    world.install("@a/count", "old", COUNT).await;
    assert_eq!(add(&world).await, json!(["old", 2]));
    world.kernel.uninstall("@a/count", false).await.unwrap();
    world.kernel.close().await;
    let mut left = left(&world.inside(""));
    left.sort();
    assert_eq!(left, ["roster.json", "roster.last.json"]);
    assert_eq!(world.fakes.running("@a/count"), 0);
    assert!(world.kernel.uninstall("@a/count", false).await.is_err());
}

#[tokio::test(start_paused = true)]
async fn the_same_version_built_again_and_again_keeps_only_a_few_copies() {
    let world = world(fake::quick()).await;
    update(&world, "2.0.0", "new", COUNT).await.unwrap();
    for count in 0..8 {
        update(&world, "2.0.0", "new", COUNT).await.unwrap();
        assert_eq!(add(&world).await, json!(["new", count + 2]));
        std::thread::sleep(Duration::from_millis(3));
    }
    let copies = world.kernel.snapshots("@a/count");
    let versions: Vec<&str> = copies.iter().map(|copy| copy.version.as_str()).collect();
    assert_eq!(versions, ["2.0.0", "2.0.0", "2.0.0", "1.0.0"]);
}

#[tokio::test(start_paused = true)]
async fn what_is_kept_elsewhere_is_forgotten_only_when_the_plugin_goes_for_good() {
    let world = world(fake::quick()).await;
    let forgotten = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&forgotten);
    let start = move |ctx: &mut Ctx| {
        ctx.forget(move |plugin| {
            lock(&seen).push(plugin.to_owned());
            Err("the vault is locked".into())
        });
        Ok(())
    };
    let released = Arc::new(Mutex::new(0));
    let count = Arc::clone(&released);
    let release = move |_: &str| *lock(&count) += 1;
    world.kernel.system("secrets", release, start).unwrap();
    update(&world, "2.0.0", "new", COUNT).await.unwrap();
    assert_eq!(*lock(&released), 0);
    world.kernel.turn_off("@a/count", Why::User).await.unwrap();
    world.kernel.turn_on("@a/count").await.unwrap();
    world.kernel.uninstall("@a/count", true).await.unwrap();
    assert!(lock(&forgotten).is_empty());
    world.install("@a/count", "old", COUNT).await;
    world.kernel.uninstall("@a/count", false).await.unwrap();
    assert_eq!(*lock(&forgotten), ["@a/count"]);
    let told = |news: &News| format!("{news:?}").contains("secrets: the vault is locked");
    assert!(lock(&world.news).iter().any(told));
}

#[tokio::test(start_paused = true)]
async fn a_folder_that_is_not_a_plugin_changes_nothing() {
    let world = world(fake::quick()).await;
    let empty = world.home.path().join("empty");
    fs::create_dir(&empty).unwrap();
    let bad = |id: &str, version: &str, more: &str| world.package(id, version, "old", more);
    let folders = [
        empty,
        bad("@a/..", "1.0.0", ""),
        bad("@A/count", "1.0.0", ""),
        bad("@a/count", "latest", ""),
        bad("@a/count", "9.0.0", "memory_mb = 513"),
        bad("@a/count", "9.0.1", "systems = [\"amiga\"]"),
        bad("@a/count", "9.0.2", "provides = [\"x/v1\", \"x/v1\"]"),
    ];
    for folder in folders {
        let result = world.kernel.install(folder.clone(), false, Patience::User).await;
        assert!(result.is_err(), "{}", folder.display());
    }
    assert_eq!(version(&world), "1.0.0");
    assert_eq!(world.kernel.plugins().len(), 1);
    assert_eq!(add(&world).await, json!(["old", 2]));
}

#[tokio::test(start_paused = true)]
async fn what_a_plugin_listens_to_is_listened_to_before_it_starts_and_while_it_is_on() {
    struct Held(Arc<Mutex<i32>>);
    impl Drop for Held {
        fn drop(&mut self) {
            *lock(&self.0) -= 1;
        }
    }
    let world = World::new();
    let count = Arc::new(Mutex::new(0));
    let (now, at_start) = (Arc::clone(&count), Arc::new(Mutex::new(Vec::new())));
    let start = |ctx: &mut app_kernel::Ctx| {
        ctx.listens("copies", move || {
            *lock(&now) += 1;
            Ok(Held(Arc::clone(&now)))
        });
        Ok(())
    };
    world.kernel.system("copies", |_| {}, start).unwrap();
    let (now, seen) = (Arc::clone(&count), Arc::clone(&at_start));
    world.fakes.script("quiet", move || {
        lock(&seen).push(*lock(&now));
        quiet()
    });
    let listens = "listens = [\"copies\"]";
    for id in ["@a/one", "@a/two"] {
        world.install(id, "quiet", listens).await;
        world.up(id).await;
    }
    assert_eq!(*lock(&at_start), [1, 1]);
    let newer = world.package("@a/one", "2.0.0", "quiet", listens);
    let kernel = &world.kernel;
    kernel.install(newer, false, Patience::User).await.unwrap();
    assert_eq!(*lock(&count), 1);
    kernel.turn_off("@a/one", Why::User).await.unwrap();
    assert_eq!(*lock(&count), 1);
    kernel.uninstall("@a/two", false).await.unwrap();
    assert_eq!(*lock(&count), 0);
    kernel.turn_on("@a/one").await.unwrap();
    assert_eq!(*lock(&count), 1);
    let newest = world.package("@a/one", "3.0.0", "quiet", "");
    kernel.install(newest, false, Patience::User).await.unwrap();
    assert_eq!(*lock(&count), 0);
    let odd = "listens = [\"nothing-like-it\"]";
    world.install("@a/odd", "quiet", odd).await;
    world.up("@a/odd").await;
    assert!(world.trouble("nothing-like-it is not listened to"));
}

#[tokio::test(start_paused = true)]
async fn a_damaged_or_unwanted_plugin_does_not_hold_up_the_rest() {
    let world = world(fake::quick()).await;
    world.fakes.script("quiet", quiet);
    world.install("@a/broken", "quiet", "").await;
    world.install("@a/unneeded", "quiet", "start_if = \"~/surely-not-there-4711\"").await;
    world.up("@a/broken").await;
    world.kernel.close().await;
    for file in files_below(&world.inside("packages/@a/broken")) {
        fs::write(file, "???").unwrap();
    }
    let world = world.again().await;
    assert_eq!(add(&world).await, json!(["old", 2]));
    assert!(matches!(
        world.kernel.status("@a/broken"),
        Some(Status::Broken { .. })
    ));
    assert_eq!(world.kernel.status("@a/unneeded"), Some(Status::NotNeeded));
    assert_eq!(world.heard("@a/unneeded", "start"), 0);
    let folder = world.package("@a/broken", "1.0.1", "quiet", "");
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up("@a/broken").await;
}

#[tokio::test(start_paused = true)]
async fn a_plugin_starts_as_soon_as_the_program_it_works_with_is_here() {
    let world = world(fake::quick()).await;
    world.fakes.script("quiet", quiet);
    let program = tempfile::tempdir().unwrap();
    let later = program.path().join("tea");
    let folder = later.to_str().unwrap().replace('\\', "/");
    let setting = "settings = [{ key = \"configDir\", kind = \"folder\", title = { zh = \"a\", en = \"a\" }, default = \"\" }]";
    world.install("@a/late", "quiet", &format!("start_if = {folder:?}")).await;
    let moved = format!("start_if = [\"~/surely-not-there-4711\", \"setting:configDir\"]\n{setting}");
    world.install("@a/moved", "quiet", &moved).await;
    world.install("@a/off", "quiet", &format!("start_if = {folder:?}")).await;
    let kernel = &world.kernel;
    for id in ["@a/late", "@a/moved", "@a/off"] {
        assert_eq!(kernel.status(id), Some(Status::NotNeeded), "{id}");
    }
    kernel.turn_off("@a/off", app_kernel::Why::User).await.unwrap();
    kernel.set("@a/moved", "configDir", Some(json!("D:/tea"))).unwrap();
    world.up("@a/moved").await;
    assert_eq!(world.heard("@a/late", "start"), 0);
    fs::create_dir(&later).unwrap();
    kernel.look_for_needed();
    world.up("@a/late").await;
    kernel.look_for_needed();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(world.heard("@a/late", "start"), 1);
    assert_eq!(world.heard("@a/off", "start"), 0);
}

#[tokio::test(start_paused = true)]
async fn a_part_runs_only_while_its_head_is_on() {
    let world = world(fake::quick()).await;
    world.fakes.script("quiet", quiet);
    world.install("@b/part", "quiet", "part_of = \"@a/head\"\nhooks = [\"tea\"]").await;
    let kernel = &world.kernel;
    assert_eq!(kernel.status("@b/part"), Some(Status::NotNeeded));
    assert_eq!(kernel.deputies().taker("tea"), None);
    world.install("@a/head", "quiet", "").await;
    world.up("@b/part").await;
    assert_eq!(kernel.parts_of("@a/head"), ["@b/part".into()]);
    assert_eq!(kernel.deputies().taker("tea").as_deref(), Some("@b/part"));
    kernel.turn_off("@a/head", Why::User).await.unwrap();
    world.until(|world| world.kernel.status("@b/part") == Some(Status::NotNeeded)).await;
    assert_eq!(kernel.deputies().taker("tea"), None);
    kernel.turn_on("@a/head").await.unwrap();
    world.up("@b/part").await;
    kernel.turn_off("@b/part", Why::User).await.unwrap();
    kernel.turn_off("@a/head", Why::User).await.unwrap();
    kernel.turn_on("@a/head").await.unwrap();
    world.up("@a/head").await;
    assert_eq!(kernel.status("@b/part"), Some(Status::Off { why: Some(Why::User) }));
    kernel.turn_on("@b/part").await.unwrap();
    world.up("@b/part").await;
    kernel.uninstall("@a/head", false).await.unwrap();
    world.until(|world| world.kernel.status("@b/part") == Some(Status::NotNeeded)).await;
}

#[tokio::test(start_paused = true)]
async fn safe_mode_starts_nothing_and_still_lists_everything() {
    let world = world(fake::quick()).await;
    world.kernel.close().await;
    let starts = world.heard("@a/count", "\"start\"");
    let next = World::at(
        Arc::clone(&world.home),
        Arc::clone(&world.fakes),
        fake::quick(),
    );
    next.kernel.start(Which::Nothing).await;
    assert_eq!(next.kernel.plugins().len(), 1);
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(next.heard("@a/count", "\"start\""), starts);
    assert!(
        next.call("count/v1", "add", json!(1))
            .await
            .unwrap_err()
            .is(Failure::NOT_READY)
    );
    next.kernel.uninstall("@a/count", false).await.unwrap();
    assert!(!lock(&next.news).is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_new_version_keeps_its_banners_and_does_not_ring_twice() {
    let world = World::new();
    let shows = |at_start: &'static [&'static str]| {
        move || {
            plain(&[], move |message, out| {
                let ids: &[&str] = match message {
                    Inbound::Start(_) => at_start,
                    Inbound::Act { .. } => &["told", "gone"],
                    _ => &[],
                };
                for id in ids {
                    out.said.push(Outbound::Put {
                        surface: Surface::new(Point::Banner, *id),
                        content: fuyu_api::raw(id).unwrap(),
                    });
                }
                Ok(())
            })
        }
    };
    world.fakes.script("old", shows(&["asks"]));
    world.fakes.script("new", shows(&["asks"]));
    let points = |ids: &[&str]| {
        let entry = |id: &&str| {
            format!(
                "{{ kind = \"island.banner/v2\", id = \"{id}\", title = {{ zh = \"条\", en = \"B\" }} }}"
            )
        };
        let entries: Vec<String> = ids.iter().map(entry).collect();
        format!("points = [{}]", entries.join(", "))
    };
    let placed = |world: &World| -> Vec<(String, u64)> {
        let all = world.kernel.placed(Point::Banner).into_iter();
        all.map(|one| (one.surface.id, one.revision)).collect()
    };
    let old = points(&["asks", "told", "gone"]);
    world.install("@a/count", "old", &old).await;
    world.up("@a/count").await;
    let act = UserAct::default();
    world.kernel.act("@a/count", Surface::page("p"), act);
    world.until(|world| placed(world).len() == 3).await;
    let before = placed(&world);
    update(&world, "2.0.0", "new", &points(&["asks", "told"]))
        .await
        .unwrap();
    let kept: Vec<_> = before.into_iter().filter(|(id, _)| id != "gone").collect();
    assert_eq!(placed(&world), kept);
    world.kernel.turn_off("@a/count", Why::User).await.unwrap();
    assert!(placed(&world).is_empty());
}

#[tokio::test(start_paused = true)]
async fn every_declared_page_must_draw_before_an_update_is_accepted() {
    let world = world(fake::quick()).await;
    world.fakes.script("half-drawn", || {
        Box::new(|message, out| {
            match message {
                Inbound::Start(start) => out.done(start.id, json!({ "serves": ["count/v1"] })),
                Inbound::Render { id, surface, .. } if surface.id == "p1" => {
                    out.done(*id, fake::page());
                }
                _ => {}
            }
            Ok(())
        })
    });
    let two_pages = "provides = [\"count/v1\"]\npoints = [{ kind = \"island.page/v2\", id = \"p1\", title = { zh = \"一\", en = \"1\" } }, { kind = \"island.page/v2\", id = \"p2\", title = { zh = \"二\", en = \"2\" } }]";
    let err = update(&world, "2.0.0", "half-drawn", two_pages)
        .await
        .unwrap_err();
    assert!(err.contains("in time"), "{err}");
    assert_eq!(version(&world), "1.0.0");
    assert_eq!(add(&world).await, json!(["old", 2]));
}

#[tokio::test(start_paused = true)]
async fn an_unsaved_state_blocks_only_its_own_snapshot_and_is_retried() {
    let world = world(Limits {
        save_after: Duration::from_secs(3600),
        ..fake::quick()
    })
    .await;
    let state = world.inside("kept/@a/count/state.json");
    fs::create_dir_all(&state).unwrap();
    let error = update(&world, "2.0.0", "new", COUNT).await.unwrap_err();
    assert!(error.contains("state could not be saved"), "{error}");
    assert!(world.kernel.snapshots("@a/count").is_empty());
    assert_eq!(add(&world).await, json!(["old", 2]));

    world.fakes.script("quiet", quiet);
    world.install("@a/other", "quiet", "").await;
    world.up("@a/other").await;
    let other = world.package("@a/other", "2.0.0", "quiet", "");
    world.kernel.install(other, false, Patience::User).await.unwrap();
    fs::remove_dir(&state).unwrap();
    update(&world, "2.0.0", "new", COUNT).await.unwrap();
    let copy = world.kernel.snapshots("@a/count").remove(0);
    let kept = world.inside("snapshots/@a/count").join(copy.name).join("kept/state.json");
    assert_eq!(fs::read(kept).unwrap(), b"2");
    assert_eq!(add(&world).await, json!(["new", 3]));
}

#[tokio::test(start_paused = true)]
async fn what_cannot_be_written_down_or_read_leaves_everything_as_it_was() {
    let world = world(fake::quick()).await;
    let roster_path = world.inside("roster.json");
    let saved_roster = fs::read(&roster_path).unwrap();
    fs::remove_file(&roster_path).unwrap();
    fs::create_dir(&roster_path).unwrap();
    assert!(update(&world, "2.0.0", "new", COUNT).await.is_err());
    fs::remove_dir(&roster_path).unwrap();
    fs::write(&roster_path, &saved_roster).unwrap();
    world.up("@a/count").await;
    assert!(world.kernel.snapshots("@a/count").is_empty());
    assert_eq!(add(&world).await, json!(["old", 2]));

    world.fakes.script("quiet", quiet);
    world.install("@a/off", "quiet", "").await;
    world.kernel.turn_off("@a/off", Why::User).await.unwrap();
    for file in files_below(&world.inside("packages/@a/off")) {
        fs::write(file, "???").unwrap();
    }
    let world = world.again().await;
    assert!(world.kernel.turn_on("@a/off").await.is_err());
    let disk: serde_json::Value =
        serde_json::from_slice(&fs::read(world.inside("roster.json")).unwrap()).unwrap();
    assert_eq!(disk["plugins"]["@a/off"]["off"], json!("user"));

    let nocode_v1 = world.package("@a/nocode", "1.0.0", "quiet", r#"themes = [{id = "day"}]"#);
    fs::remove_file(nocode_v1.join("plugin.wasm")).unwrap();
    world.kernel.install(nocode_v1, false, Patience::User).await.unwrap();
    assert_eq!(world.kernel.status("@a/nocode"), Some(Status::Idle));
    world.fakes.script("dies", || Box::new(|_, _| crash()));
    let nocode_v2 = world.package("@a/nocode", "2.0.0", "dies", "");
    assert!(world.kernel.install(nocode_v2, false, Patience::User).await.is_err());
    assert_eq!(world.kernel.status("@a/nocode"), Some(Status::Idle));
}

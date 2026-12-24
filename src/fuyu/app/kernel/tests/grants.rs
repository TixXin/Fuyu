mod fake;

use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use app_kernel::{Allowed, Patience, Status, Which, Why};
use fake::{World, lock, quiet};
use fuyu_api::{Point, Surface};

const ID: &str = "@a/one";
const OLD: &str = "hosts = [\"a.com\"]\nopen_schemes = [\"ms-settings\"]\nfolders = [\"~/one\"]\ndatabases = [\"{config}/x/state.db\"]";
const NEW: &str =
    "hosts = [\"a.com\", \"b.com\"]\nlocal_network = true\nfolders = [\"~/one\", \"~/two\"]";

fn hosts(names: &[&str]) -> Allowed {
    Allowed {
        hosts: names.iter().map(|name| (*name).to_owned()).collect(),
        ..Allowed::default()
    }
}

async fn world() -> World {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    world.install(ID, "quiet", OLD).await;
    world.up(ID).await;
    world
}

async fn update(world: &World, more: &str) {
    let folder = world.package(ID, "2.0.0", "quiet", more);
    let updated = world.kernel.install(folder, false, Patience::User).await;
    updated.unwrap();
    world.up(ID).await;
}

fn in_home(name: &str) -> PathBuf {
    std::env::home_dir().unwrap().join(name)
}

#[tokio::test(start_paused = true)]
async fn only_what_the_manifest_names_is_allowed() {
    let world = world().await;
    world.install("@a/plain", "quiet", "").await;
    let grants = world.kernel.grants();
    assert_eq!(grants.hosts(ID), ["a.com"]);
    assert_eq!(grants.open_schemes(ID), ["ms-settings"]);
    assert!(!grants.local_network(ID));
    let databases = grants.databases(ID);
    assert!(databases.len() == 1 && databases[0].is_absolute());
    assert!(databases[0].ends_with("x/state.db"));
    assert_eq!(*lock(&world.fakes.folders)[0], [in_home("one")]);
    for other in ["@a/plain", "@a/missing", ""] {
        assert!(grants.hosts(other).is_empty() && grants.open_schemes(other).is_empty());
        assert!(!grants.local_network(other) && grants.databases(other).is_empty());
    }
    world.kernel.keeps_port(4711);
    assert_eq!(grants.own_ports(), [4711]);
}

#[tokio::test(start_paused = true)]
async fn what_a_new_version_adds_waits_for_the_user() {
    let world = world().await;
    update(&world, NEW).await;
    let grants = world.kernel.grants();
    let asks = world.kernel.plugins()[0].asks.clone();
    assert_eq!(asks.hosts, BTreeSet::from(["b.com".to_owned()]));
    assert_eq!(asks.folders, BTreeSet::from(["~/two".to_owned()]));
    assert!(asks.local_network && !grants.local_network(ID));
    assert_eq!(grants.hosts(ID), ["a.com"]);
    assert!(grants.open_schemes(ID).is_empty());
    let world = world.again().await;
    world.up(ID).await;
    let grants = world.kernel.grants();
    assert_eq!(grants.hosts(ID), ["a.com"]);
    assert_eq!(world.kernel.plugins()[0].asks, asks);
    let launches = world.fakes.launches.load(Ordering::SeqCst);
    world
        .kernel
        .allow(ID, hosts(&["b.com", "c.com"]))
        .await
        .unwrap();
    assert_eq!(grants.hosts(ID), ["a.com", "b.com"]);
    assert_eq!(world.fakes.launches.load(Ordering::SeqCst), launches);
    world.kernel.allow(ID, asks).await.unwrap();
    world.up(ID).await;
    assert!(grants.local_network(ID) && world.kernel.plugins()[0].asks.is_nothing());
    let folders = lock(&world.fakes.folders).last().cloned();
    assert_eq!(folders, Some(vec![in_home("one"), in_home("two")]));
}

#[tokio::test(start_paused = true)]
async fn taking_something_back_closes_what_is_open_and_lasts() {
    let world = world().await;
    let closed = Arc::new(AtomicUsize::new(0));
    let counts = Arc::clone(&closed);
    let release = move |plugin: &str| {
        assert_eq!(plugin, ID);
        counts.fetch_add(1, Ordering::SeqCst);
    };
    world.kernel.system("net", release, |_| Ok(())).unwrap();
    world.kernel.forbid(ID, hosts(&["a.com"])).await.unwrap();
    assert_eq!(closed.load(Ordering::SeqCst), 1);
    assert!(world.kernel.grants().hosts(ID).is_empty());
    world.up(ID).await;
    assert_eq!(world.fakes.running(ID), 1);
    world.kernel.forbid(ID, hosts(&["a.com"])).await.unwrap();
    assert_eq!(closed.load(Ordering::SeqCst), 1);
    let world = world.again().await;
    assert!(world.kernel.grants().hosts(ID).is_empty());
    assert_eq!(world.kernel.plugins()[0].asks, hosts(&["a.com"]));
    let missing = world.kernel.forbid("@a/none", Allowed::default()).await;
    assert!(missing.is_err());
}

#[tokio::test(start_paused = true)]
async fn a_change_does_not_wake_a_plugin_that_is_off() {
    let world = world().await;
    world.kernel.turn_off(ID, Why::User).await.unwrap();
    world.kernel.forbid(ID, hosts(&["a.com"])).await.unwrap();
    let off = Some(Status::Off {
        why: Some(Why::User),
    });
    assert_eq!(world.kernel.status(ID), off);
    world.kernel.turn_on(ID).await.unwrap();
    world.up(ID).await;
    let world = world.again_with(Which::Nothing).await;
    world.kernel.allow(ID, hosts(&["a.com"])).await.unwrap();
    assert_eq!(
        world.kernel.status(ID),
        Some(Status::Off {
            why: Some(Why::Paused)
        })
    );
    assert_eq!(world.fakes.running(ID), 0);
}

#[tokio::test(start_paused = true)]
async fn it_is_known_whose_settings_page_is_shown() {
    let world = world().await;
    let grants = world.kernel.grants();
    let page = Surface::new(Point::Settings, "s");
    world
        .kernel
        .visible(ID, Surface::new(Point::IslandPage, "p"), true);
    assert!(!grants.settings_shown(ID));
    world.kernel.visible(ID, page.clone(), true);
    assert!(grants.settings_shown(ID) && !grants.settings_shown("@a/two"));
    world.kernel.visible(ID, page, false);
    assert!(!grants.settings_shown(ID));
}

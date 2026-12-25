mod fake;

use app_kernel::Patience;
use fake::{World, quiet};

fn world() -> World {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    world
}

async fn put(world: &World, id: &str, version: &str, official: bool) -> Result<(), String> {
    let folder = world.package(id, version, "quiet", "");
    let done = world.kernel.install(folder, official, Patience::User).await;
    done.map(drop)
}

fn deputy(world: &World) -> Option<String> {
    world.kernel.deputy().map(|id| id.to_string())
}

fn version(world: &World, id: &str) -> Option<String> {
    let mut all = world.kernel.plugins().into_iter();
    all.find(|plugin| &*plugin.id == id).map(|plugin| plugin.version)
}

#[tokio::test(start_paused = true)]
async fn a_package_from_a_file_cannot_take_an_official_name() {
    let world = world();
    let refused = put(&world, "@fuyu/asks", "9.9.9", false).await.unwrap_err();
    assert!(refused.contains("@fuyu/"), "{refused}");
    assert_eq!(version(&world, "@fuyu/asks"), None);
    put(&world, "@fuyu/asks", "1.0.0", true).await.unwrap();
    world.kernel.choose_deputy(Some("@fuyu/asks")).unwrap();
    assert!(put(&world, "@fuyu/asks", "9.9.9", false).await.is_err());
    assert_eq!(version(&world, "@fuyu/asks").as_deref(), Some("1.0.0"));
    assert_eq!(deputy(&world).as_deref(), Some("@fuyu/asks"));
    let left = std::fs::read_dir(world.inside("packages/@fuyu/asks")).unwrap();
    assert_eq!(left.count(), 1);
}

#[tokio::test(start_paused = true)]
async fn another_source_does_not_answer_for_the_user_until_it_is_chosen_again() {
    let world = world();
    put(&world, "@a/asks", "1.0.0", true).await.unwrap();
    world.kernel.choose_deputy(Some("@a/asks")).unwrap();
    put(&world, "@a/asks", "1.1.0", true).await.unwrap();
    assert_eq!(deputy(&world).as_deref(), Some("@a/asks"));
    assert_eq!(world.kernel.lapsed_deputy(), None);
    put(&world, "@a/asks", "1.2.0", false).await.unwrap();
    assert_eq!(deputy(&world), None);
    assert_eq!(world.kernel.lapsed_deputy().as_deref(), Some("@a/asks"));
    world.kernel.choose_deputy(Some("@a/asks")).unwrap();
    assert_eq!(world.kernel.lapsed_deputy(), None);
    put(&world, "@a/asks", "1.3.0", false).await.unwrap();
    assert_eq!(deputy(&world), None);
    let world = world.again().await;
    assert_eq!(deputy(&world), None);
    assert_eq!(world.kernel.lapsed_deputy().as_deref(), Some("@a/asks"));
    world.kernel.choose_deputy(None).unwrap();
    assert_eq!(world.kernel.lapsed_deputy(), None);
}

#[tokio::test(start_paused = true)]
async fn a_developer_brings_any_name_and_keeps_the_choice_while_building_in_one_folder() {
    let world = world();
    put(&world, "@fuyu/asks", "1.0.0", true).await.unwrap();
    world.kernel.choose_deputy(Some("@fuyu/asks")).unwrap();
    let folder = world.package("@fuyu/asks", "1.0.1", "quiet", "");
    world.kernel.develop(folder.clone()).await.unwrap();
    assert_eq!(version(&world, "@fuyu/asks").as_deref(), Some("1.0.1"));
    assert_eq!(deputy(&world), None);
    world.kernel.choose_deputy(Some("@fuyu/asks")).unwrap();
    world.kernel.develop(folder).await.unwrap();
    assert_eq!(deputy(&world).as_deref(), Some("@fuyu/asks"));
    let elsewhere = world.package("@fuyu/asks", "1.0.2", "quiet", "");
    world.kernel.develop(elsewhere).await.unwrap();
    assert_eq!(deputy(&world), None);
}

#[tokio::test(start_paused = true)]
async fn going_back_to_a_version_brings_back_where_it_came_from() {
    let world = world();
    put(&world, "@a/asks", "1.0.0", false).await.unwrap();
    put(&world, "@a/asks", "2.0.0", true).await.unwrap();
    world.kernel.choose_deputy(Some("@a/asks")).unwrap();
    let before = world.kernel.snapshots("@a/asks");
    world.kernel.go_back_to("@a/asks", &before[0].name).await.unwrap();
    assert_eq!(version(&world, "@a/asks").as_deref(), Some("1.0.0"));
    assert!(!world.kernel.plugins()[0].official);
    assert_eq!(deputy(&world), None);
}

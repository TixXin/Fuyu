mod fake;

use app_kernel::{Patience, Source, Status, Why};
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
async fn a_trial_runs_in_the_process_of_its_source_even_when_it_fails() {
    let world = world();
    let id = "@a/asks";
    put(&world, id, "1.0.0", true).await.unwrap();
    world.up(id).await;
    world.fakes.script("dies", || Box::new(|_, _| fake::crash()));
    let bad = world.package(id, "1.1.0", "dies", "");
    assert!(world.kernel.develop(bad).await.is_err());
    world.up(id).await;
    assert_eq!(world.kernel.plugins()[0].source, Source::Official);
    assert_eq!(*fake::lock(&world.fakes.official), [true, false, true]);

    let next = world.package(id, "2.0.0", "quiet", "");
    world.kernel.develop(next).await.unwrap();
    let before = world.kernel.snapshots(id).remove(0);
    world.kernel.go_back_to(id, &before.name).await.unwrap();
    assert_eq!(*fake::lock(&world.fakes.official), [true, false, true, false, true]);
    assert_eq!(world.kernel.plugins()[0].source, Source::Official);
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

#[tokio::test(start_paused = true)]
async fn the_market_answers_for_what_it_brought_but_never_for_an_official_name() {
    let world = world();
    let bring = async |id: &str, version: &str, source: Source| {
        let folder = world.package(id, version, "quiet", "");
        world.kernel.install_from(folder, source, Patience::User).await.map(drop)
    };
    assert!(bring("@fuyu/asks", "1.0.0", Source::Market).await.is_err());
    bring("@a/asks", "1.0.0", Source::Market).await.unwrap();
    world.kernel.choose_deputy(Some("@a/asks")).unwrap();
    bring("@a/asks", "1.1.0", Source::Market).await.unwrap();
    assert_eq!(deputy(&world).as_deref(), Some("@a/asks"));
    let world = world.again().await;
    assert_eq!(world.kernel.plugins()[0].source, Source::Market);
    assert!(!world.kernel.plugins()[0].official);
    put(&world, "@a/asks", "1.2.0", false).await.unwrap();
    assert_eq!(world.kernel.plugins()[0].source, Source::File);
    assert_eq!(deputy(&world), None);
}

#[tokio::test(start_paused = true)]
async fn a_withdrawn_plugin_stays_off_until_it_is_no_longer_withdrawn() {
    let world = world();
    put(&world, "@a/asks", "1.0.0", false).await.unwrap();
    let why = Why::Revoked { detail: "bad".into() };
    world.kernel.turn_off("@a/asks", why.clone()).await.unwrap();
    assert!(world.kernel.turn_on("@a/asks").await.unwrap_err().contains("bad"));
    put(&world, "@a/asks", "1.0.1", false).await.unwrap();
    assert_eq!(world.kernel.status("@a/asks"), Some(Status::Off { why: Some(why) }));
    world.kernel.no_longer_revoked("@a/asks").await.unwrap();
    world.kernel.turn_on("@a/asks").await.unwrap();
    world.kernel.turn_off("@a/asks", Why::User).await.unwrap();
    world.kernel.no_longer_revoked("@a/asks").await.unwrap();
    assert_eq!(world.kernel.status("@a/asks"), Some(Status::Off { why: Some(Why::User) }));
}

#[tokio::test(start_paused = true)]
async fn what_the_kernel_offers_is_what_was_registered_and_the_points() {
    let world = world();
    assert!(world.kernel.offers("island.page/v2"));
    assert!(!world.kernel.offers("no-such-thing/v1"));
}

#[tokio::test(start_paused = true)]
async fn only_what_was_started_from_the_very_files_of_a_folder_is_a_copy_of_it() {
    let world = world();
    let folder = world.package("@a/asks", "1.0.0", "quiet", "");
    let launched = world.kernel.launched();
    assert!(!launched.is_copy_of("@a/asks", &folder));
    let install = |folder: &std::path::Path, official| {
        let folder = folder.to_owned();
        world.kernel.install(folder, official, Patience::User)
    };
    install(&folder, true).await.unwrap();
    assert!(launched.is_copy_of("@a/asks", &folder));
    assert!(!launched.is_copy_of("@a/other", &folder));
    assert!(!launched.is_copy_of("@a/asks", &folder.join("nothing")));
    let newer = world.package("@a/asks", "1.1.0", "quiet", "");
    assert!(!launched.is_copy_of("@a/asks", &newer));
    install(&newer, true).await.unwrap();
    assert!(!launched.is_copy_of("@a/asks", &folder));
    assert!(launched.is_copy_of("@a/asks", &newer));
    std::fs::write(newer.join(app_kernel::CODE), "another").unwrap();
    assert!(!launched.is_copy_of("@a/asks", &newer));
}

mod fake;

use app_kernel::{Status, Why};
use fake::{World, quiet};

#[tokio::test(start_paused = true)]
async fn a_part_runs_only_while_its_head_is_on() {
    let world = World::with(fake::quick());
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

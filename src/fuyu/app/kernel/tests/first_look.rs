mod fake;

use std::time::Duration;

use app_kernel::Patience;
use fake::{World, plain, quiet};
use fuyu_api::{Failure, Inbound, Outbound};
use fuyu_api::view::{self, Node};
use serde_json::json;

const PAGES: &str = "points = [{ kind = \"island.page/v2\", id = \"one\", title = { zh = \"页\", en = \"P\" } }, { kind = \"island.page/v2\", id = \"two\", title = { zh = \"页\", en = \"P\" } }]";

fn world() -> World {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    world.fakes.script("draws-nothing", || {
        plain(&[], |message, out| {
            if matches!(message, Inbound::Render { .. }) {
                out.said.pop();
            }
            Ok(())
        })
    });
    world
}

async fn try_out(world: &World, script: &str) -> String {
    let folder = world.package("@a/asks", "2.0.0", script, PAGES);
    let trying = world.kernel.install(folder, false, Patience::User);
    let tried = tokio::time::timeout(Duration::from_secs(60), trying).await;
    tried.expect("the update never ends").unwrap_err()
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
async fn a_successful_reply_must_still_be_a_drawable_page() {
    let world = world();
    put(&world, "@a/asks", "1.0.0", true).await.unwrap();
    world.up("@a/asks").await;
    for invalid in [
        json!("ok"),
        json!(Node::Button(view::button(""))),
        json!(Node::Text(view::text("x".repeat(view::BYTE_LIMIT)))),
    ] {
        world.fakes.script("bad-page", move || {
            let invalid = invalid.clone();
            plain(&[], move |message, out| {
                if let Inbound::Render { id, surface, .. } = message
                    && surface.id == "one"
                {
                    out.said.pop();
                    out.done(*id, invalid.clone());
                }
                Ok(())
            })
        });
        let error = try_out(&world, "bad-page").await;
        assert!(error.contains("could not be drawn"), "{error}");
        assert_eq!(version(&world, "@a/asks").as_deref(), Some("1.0.0"));
        world.up("@a/asks").await;
    }
    let folder = world.package("@a/asks", "2.0.0", "quiet", PAGES);
    world.kernel.install(folder, false, Patience::User).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn an_update_that_did_not_work_leaves_the_choice_alone() {
    let world = world();
    put(&world, "@a/asks", "1.0.0", false).await.unwrap();
    world.up("@a/asks").await;
    world.kernel.choose_deputy(Some("@a/asks")).unwrap();
    let error = try_out(&world, "draws-nothing").await;
    assert!(error.contains("in time"), "{error}");
    assert_eq!(version(&world, "@a/asks").as_deref(), Some("1.0.0"));
    assert_eq!(deputy(&world).as_deref(), Some("@a/asks"));
    world.up("@a/asks").await;
}

#[tokio::test(start_paused = true)]
async fn every_page_of_a_new_version_has_to_be_drawn() {
    let world = world();
    world.fakes.script("draws-one", || {
        plain(&[], |message, out| {
            if let Inbound::Render { id, surface, .. } = message
                && surface.id == "two"
            {
                let failure = Failure::new("bad", "cannot draw two");
                out.said.pop();
                out.said.push(Outbound::Failed { id: *id, failure });
            }
            Ok(())
        })
    });
    put(&world, "@a/asks", "1.0.0", false).await.unwrap();
    world.up("@a/asks").await;
    let error = try_out(&world, "draws-one").await;
    assert!(error.contains("cannot draw two"), "{error}");
    assert_eq!(version(&world, "@a/asks").as_deref(), Some("1.0.0"));
}

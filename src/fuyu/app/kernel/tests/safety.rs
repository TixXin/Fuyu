mod fake;

use app_kernel::{Holder, Status, Verdict, Which, Why};
use fake::{World, echo, lock, quiet};
use serde_json::json;

fn running(world: &World) -> Vec<String> {
    let all = world.kernel.plugins().into_iter();
    all.filter(|plugin| plugin.status == Status::Running)
        .map(|plugin| plugin.id.to_string())
        .collect()
}

#[tokio::test(start_paused = true)]
async fn the_bad_one_is_found_and_only_that_one_stays_off() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    let names = ["@a/one", "@a/two", "@a/three", "@a/four", "@a/five"];
    for name in names {
        world.install(name, "quiet", "").await;
        world.up(name).await;
    }
    world.kernel.turn_off("@a/five", Why::User).await.unwrap();
    assert!(world.kernel.answer_hunt(true).await.is_err());
    let hunt = world.kernel.begin_hunt().await.unwrap();
    assert_eq!((hunt.paused.len(), running(&world).len()), (4, 0));
    assert!(world.kernel.turn_on("@a/two").await.is_err());
    let mut world = world.again().await;
    let mut bad = false;
    let found = loop {
        let Verdict::Again(hunt) = world.kernel.answer_hunt(bad).await.unwrap() else {
            break world.kernel.status("@a/two");
        };
        assert!(hunt.step < 6);
        bad = !hunt.paused.contains(&"@a/two".to_owned());
        world = world.again().await;
        for name in names {
            let paused = hunt.paused.iter().any(|paused| paused == name);
            if !paused && name != "@a/five" {
                world.up(name).await;
            }
        }
        assert_eq!(running(&world).len(), 4 - hunt.paused.len());
        assert_eq!(world.kernel.hunt(), Some(hunt));
    };
    assert!(matches!(
        found,
        Some(Status::Off {
            why: Some(Why::Faults { .. })
        })
    ));
    for name in ["@a/one", "@a/three", "@a/four"] {
        world.up(name).await;
    }
    assert_eq!(running(&world).len(), 3);
    assert_eq!(
        world.kernel.status("@a/five"),
        Some(Status::Off {
            why: Some(Why::User)
        })
    );
    assert_eq!(world.kernel.hunt(), None);
    world.kernel.begin_hunt().await.unwrap();
    world.kernel.end_hunt().await.unwrap();
    world.up("@a/one").await;
}

#[tokio::test(start_paused = true)]
async fn a_plugin_kept_off_by_safe_mode_does_not_answer_and_is_not_forgotten() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world
        .install("@a/echo", "echo", "provides = [\"echo/v1\"]")
        .await;
    let world = world.again_with(Which::Nothing).await;
    let paused = Status::Off {
        why: Some(Why::Paused),
    };
    assert_eq!(world.kernel.status("@a/echo"), Some(paused));
    assert_eq!(
        world.kernel.holder("echo/v1"),
        Holder::Vacant {
            was: "@a/echo".into()
        }
    );
    assert!(world.call("echo/v1", "say", json!(1)).await.is_err());
    world.kernel.turn_on("@a/echo").await.unwrap();
    world.up("@a/echo").await;
    let world = world.again_with(Which::Nothing).await.again().await;
    world.up("@a/echo").await;
}

#[tokio::test(start_paused = true)]
async fn official_plugins_go_back_to_the_version_before_only_once() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    for version in ["1.9.0", "1.10.0"] {
        let folder = world.package("@fuyu/list", version, "quiet", "");
        let patience = app_kernel::Patience::User;
        world.kernel.install(folder, true, patience).await.unwrap();
        world.up("@fuyu/list").await;
    }
    world.install("@a/other", "quiet", "").await;
    let version = |world: &World| {
        let all = world.kernel.plugins().into_iter();
        let mut all = all.filter(|plugin| &*plugin.id == "@fuyu/list");
        all.next().unwrap().version
    };
    assert_eq!(version(&world), "1.10.0");
    lock(&world.news).clear();
    let world = world.again_with(Which::OfficialBefore).await;
    world.up("@fuyu/list").await;
    assert_eq!(version(&world), "1.9.0");
    assert!(world.trouble("went back to 1.9.0"));
    assert_eq!(running(&world), ["@fuyu/list"]);
    let world = world.again_with(Which::OfficialBefore).await;
    world.up("@fuyu/list").await;
    assert_eq!(version(&world), "1.9.0");
    assert_eq!(world.kernel.snapshots("@fuyu/list").len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_search_answered_in_safe_mode_starts_nothing_until_the_next_usual_start() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    for name in ["@a/one", "@a/two"] {
        world.install(name, "quiet", "").await;
        world.up(name).await;
    }
    let world = world.again_with(Which::Nothing).await;
    world.kernel.begin_hunt().await.unwrap();
    let Verdict::Again(hunt) = world.kernel.answer_hunt(false).await.unwrap() else {
        panic!("two are left");
    };
    assert!(running(&world).is_empty());
    let world = world.again().await;
    let left = ["@a/one", "@a/two"].map(str::to_owned);
    let left: Vec<String> = left
        .into_iter()
        .filter(|name| !hunt.paused.contains(name))
        .collect();
    assert_eq!(left.len(), 1);
    world.up(&left[0]).await;
    assert_eq!(running(&world), left);
    let world = world.again_with(Which::Nothing).await;
    world.kernel.end_hunt().await.unwrap();
    assert!(world.kernel.hunt().is_none() && running(&world).is_empty());
    let world = world.again().await;
    world.up("@a/one").await;
    world.up("@a/two").await;
}

#[tokio::test(start_paused = true)]
async fn official_plugins_can_roll_back_from_release_to_prerelease() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    for ver in ["1.0.0-beta.1", "1.0.0"] {
        let folder = world.package("@fuyu/beta", ver, "quiet", "");
        world
            .kernel
            .install(folder, true, app_kernel::Patience::User)
            .await
            .unwrap();
        world.up("@fuyu/beta").await;
    }
    let world = world.again_with(Which::OfficialBefore).await;
    world.up("@fuyu/beta").await;
    let ver = world
        .kernel
        .plugins()
        .into_iter()
        .find(|plugin| &*plugin.id == "@fuyu/beta")
        .unwrap()
        .version;
    assert_eq!(ver, "1.0.0-beta.1");
}

#[tokio::test(start_paused = true)]
async fn a_plugin_installed_again_while_plugins_are_paused_runs() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.fakes.script("spare", || {
        fake::plain(&["spare/v1"], |message, out| {
            if let fuyu_api::Inbound::Call { id, .. } = message {
                out.done(*id, json!("spare"));
            }
            Ok(())
        })
    });
    let echo_provides = "provides = [\"echo/v1\"]";
    world.install("@a/one", "echo", echo_provides).await;
    world.install("@b/two", "echo", echo_provides).await;
    world.kernel.choose("echo/v1", "@a/one").unwrap();
    world.kernel.uninstall("@a/one", true).await.unwrap();
    assert_eq!(
        world.kernel.holder("echo/v1"),
        Holder::Vacant {
            was: "@a/one".into()
        }
    );

    world
        .install("@b/spare", "spare", "provides = [\"spare/v1\"]")
        .await;
    let world = world.again_with(Which::Nothing).await;
    world.kernel.uninstall("@b/spare", false).await.unwrap();
    world
        .install("@b/spare", "spare", "provides = [\"spare/v1\"]")
        .await;
    assert_eq!(
        world.call("spare/v1", "x", json!(1)).await.unwrap(),
        "spare"
    );
}

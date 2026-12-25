mod fake;

use std::time::Duration;

use app_kernel::{Status, Why};
use fake::{Act, World, plain};
use fuyu_api::{Inbound, Outbound, Point, Surface, raw};
use serde_json::json;

const SPEAKER: &str = "@a/speaker";
const MORE: &str = "provides = [\"speak/v1\"]";
const START: &str = "\"start\"";

fn speaker() -> Act {
    plain(&["speak/v1"], |message, out| {
        match message {
            Inbound::Start(start) => out.said.push(Outbound::Put {
                surface: Surface::new(Point::Collapsed, "bar"),
                content: raw(&start.locale).unwrap(),
            }),
            Inbound::Call { id, method, .. } => match method.as_str() {
                "keep" => {
                    out.keep(json!("kept"));
                    out.done(*id, json!(null));
                }
                "never" => {}
                _ => {
                    let state = out.state.clone();
                    out.done(*id, state);
                }
            },
            _ => {}
        }
        Ok(())
    })
}

async fn world() -> World {
    let world = World::new();
    world.fakes.script("speaker", speaker);
    world.install(SPEAKER, "speaker", MORE).await;
    world.up(SPEAKER).await;
    world
}

fn bar(world: &World) -> Vec<String> {
    let all = world.kernel.placed(Point::Collapsed).into_iter();
    all.map(|placed| placed.content.get().to_owned()).collect()
}

async fn a_while(secs: u64) {
    tokio::time::sleep(Duration::from_secs(secs)).await;
}

#[tokio::test(start_paused = true)]
async fn a_plugin_in_sight_speaks_the_new_language_and_keeps_its_state() {
    let world = world().await;
    let page = Surface::new(Point::Collapsed, "bar");
    world.kernel.visible(SPEAKER, page, true);
    world.call("speak/v1", "keep", json!(null)).await.unwrap();
    assert_eq!(bar(&world), ["\"zh-CN\""]);
    world.kernel.set_locale("en");
    a_while(2).await;
    assert_eq!(world.kernel.status(SPEAKER), Some(Status::Running));
    assert_eq!(bar(&world), ["\"en\""]);
    let kept = world.call("speak/v1", "say", json!(null)).await;
    assert_eq!(kept.unwrap(), json!("kept"));
    for _ in 0..3 {
        world.kernel.set_locale("en");
        a_while(2).await;
    }
    assert_eq!(world.heard(SPEAKER, START), 2);
}

#[tokio::test(start_paused = true)]
async fn it_finishes_what_it_does_first_but_not_forever() {
    let world = world().await;
    let never = world.call("speak/v1", "never", json!(null));
    let rest = async {
        a_while(1).await;
        world.kernel.set_locale("en");
        a_while(5).await;
        assert_eq!(world.heard(SPEAKER, START), 1);
        a_while(10).await;
        assert_eq!(bar(&world), ["\"en\""]);
    };
    let (never, ()) = tokio::join!(never, rest);
    never.unwrap_err();
}

#[tokio::test(start_paused = true)]
async fn a_language_taken_back_in_time_starts_nothing() {
    let world = world().await;
    let never = world.call("speak/v1", "never", json!(null));
    let rest = async {
        a_while(1).await;
        world.kernel.set_locale("en");
        a_while(1).await;
        world.kernel.set_locale("zh-CN");
    };
    let (never, ()) = tokio::join!(never, rest);
    never.unwrap_err();
    a_while(20).await;
    assert_eq!(world.heard(SPEAKER, START), 1);
}

#[tokio::test(start_paused = true)]
async fn what_a_resting_plugin_left_on_the_bar_changes_too_and_one_that_is_off_stays_off() {
    let world = world().await;
    a_while(120).await;
    assert_eq!(world.kernel.status(SPEAKER), Some(Status::Idle));
    world.kernel.set_locale("en");
    a_while(2).await;
    assert_eq!(bar(&world), ["\"en\""]);
    world.kernel.turn_off(SPEAKER, Why::User).await.unwrap();
    world.kernel.set_locale("zh-CN");
    a_while(2).await;
    assert_eq!(world.heard(SPEAKER, START), 2);
    world.kernel.turn_on(SPEAKER).await.unwrap();
    world.up(SPEAKER).await;
    assert_eq!(bar(&world), ["\"zh-CN\""]);
}

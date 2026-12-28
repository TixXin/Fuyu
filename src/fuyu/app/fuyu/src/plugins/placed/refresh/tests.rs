use fuyu_api::{Surface, raw};
use fuyu_view::Trail;

use super::*;
use crate::{offer::fake, plugins::placed::Presses};

const A: &str = "@a/stable";
const B: &str = "@b/clock";

async fn installed() -> fake::World {
    let world = fake::World::new();
    world.fakes.script("quiet", fake::quiet);
    for plugin in [A, B] {
        world.install(plugin, "quiet", "").await;
        world.up(plugin).await;
    }
    world
}

fn item(plugin: &str, id: &str, revision: u64) -> Placed {
    Placed {
        plugin: plugin.into(),
        surface: Surface::new(Point::Collapsed, id).with_instance(Some("one".into())),
        revision,
        content: raw(&Trail::new().with_name(revision.to_string())).unwrap().into(),
        by_user: false,
    }
}

#[tokio::test]
async fn a_conflict_cancels_the_read_even_if_the_same_original_entry_returns() {
    let world = installed().await;
    let states = world.kernel.plugin_states();
    let mut presses = Presses::default();
    let a = item(A, "words", 1);
    let mut second = a.clone();
    second.surface.instance = Some("two".into());
    presses.observe_trails(vec![a.clone()], &states);
    presses.request_trails(None);
    let old = presses.refresh.start().unwrap();
    presses.observe_trails(vec![second, a.clone()], &states);
    assert!(presses.refresh.order.is_empty());
    presses.observe_trails(vec![a.clone()], &states);
    presses.request_trails(None);
    assert!(presses.refresh.complete(&old));
    assert!(!presses.refresh.accepts(&old));
    let fresh = presses.refresh.start().unwrap();
    assert!(!presses.refresh.complete(&old));
    assert!(presses.refresh.complete(&fresh));
    assert!(presses.refresh.accepts(&fresh));
    presses.observe_trails(vec![], &states);
    presses.observe_trails(vec![a], &states);
    assert!(!presses.refresh.accepts(&fresh));
    world.kernel.close().await;
}

#[tokio::test]
async fn only_the_latest_clock_waits_and_the_stable_result_uses_the_new_order() {
    let world = installed().await;
    let states = world.kernel.plugin_states();
    let mut refresh = Refresh::default();
    let a = item(A, "words", 1);
    refresh.observe(vec![item(B, "clock", 2), a.clone()], &states);
    refresh.request(|_| true);
    let slow = refresh.start().unwrap();
    let stable = refresh.start().unwrap();
    for tick in 3..=200 {
        refresh.observe(vec![a.clone(), item(B, "clock", tick)], &states);
        refresh.request(|_| true);
        assert!(refresh.start().is_none());
        assert_eq!(refresh.waiting.len(), 1);
    }
    assert!(refresh.complete(&stable));
    assert!(refresh.accepts(&stable));
    assert_eq!(refresh.order, [key(&stable.placed), key(&slow.placed)]);
    assert!(refresh.complete(&slow));
    assert!(!refresh.accepts(&slow));
    let latest = refresh.start().unwrap();
    assert_eq!(latest.placed.revision, 200);
    assert!(refresh.complete(&latest));
    assert!(refresh.accepts(&latest));
    assert!(!refresh.accepts(&slow));
    assert!(refresh.start().is_none());
    world.kernel.close().await;
}

#[tokio::test]
async fn a_matching_key_and_revision_do_not_prove_the_content_instance_or_package() {
    let world = installed().await;
    let states = world.kernel.plugin_states();
    let mut refresh = Refresh::default();
    let a = item(A, "words", 1);
    refresh.observe(vec![a.clone()], &states);
    refresh.request(|_| true);
    let job = refresh.start().unwrap();
    let mut other = a.clone();
    other.surface.instance = Some("two".into());
    refresh.observe(vec![other], &states);
    assert!(!refresh.accepts(&job));
    assert!(refresh.complete(&job));
    refresh.observe(vec![a.clone()], &states);
    refresh.request(|_| true);
    let job = refresh.start().unwrap();
    refresh.observe(vec![item(A, "words", 1)], &states);
    assert!(!refresh.accepts(&job));
    assert!(refresh.complete(&job));
    refresh.observe(vec![a.clone()], &states);
    refresh.request(|_| true);
    let job = refresh.start().unwrap();
    world.fakes.script("replacement", fake::quiet);
    world.install(A, "replacement", "").await;
    world.up(A).await;
    refresh.observe(vec![a], &world.kernel.plugin_states());
    assert!(!refresh.accepts(&job));
    world.kernel.close().await;
}

#[tokio::test]
async fn a_busy_key_cannot_take_the_slot_of_an_older_waiting_neighbour() {
    let world = installed().await;
    let third = "@c/third";
    world.install(third, "quiet", "").await;
    world.up(third).await;
    let states = world.kernel.plugin_states();
    let mut refresh = Refresh::default();
    let mut items = vec![
        item(A, "clock", 1), item(A, "second", 2),
        item(B, "words", 3), item(B, "second", 4), item(third, "last", 5),
    ];
    refresh.observe(items.clone(), &states);
    refresh.request(|_| true);
    let active: Vec<_> = std::iter::from_fn(|| refresh.start()).collect();
    assert_eq!(active.len(), DECODERS);
    for revision in 6..=100 {
        items[0] = item(A, "clock", revision);
        refresh.observe(items.clone(), &states);
        refresh.request(|_| true);
        assert!(refresh.start().is_none());
    }
    assert_eq!(refresh.waiting.len(), 2);
    assert!(refresh.complete(&active[0]));
    let next = refresh.start().unwrap();
    assert_eq!(next.placed.plugin.as_ref(), third);
    assert!(refresh.complete(&active[3]));
    let clock = refresh.start().unwrap();
    assert_eq!(clock.placed.revision, 100);
    assert!(!refresh.complete(&active[0]));
    assert!(refresh.complete(&clock));
    world.kernel.close().await;
}

use fuyu_api::{Surface, raw};
use fuyu_view::Trail;

use super::*;
use crate::{offer::fake, plugins::placed::Presses};

const A: &str = "@a/stable";
const B: &str = "@b/clock";

async fn installed() -> fake::World {
    let world = fake::World::new();
    world.fakes.script("quiet", fake::quiet);
    world.install(A, "quiet", "").await;
    world.fakes.node.store(true, std::sync::atomic::Ordering::SeqCst);
    let folder = world.package(B, "1.0.0", "quiet", "runtime = \"node\"");
    std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    world.kernel.install(folder, false, app_kernel::Patience::User).await.unwrap();
    world.up(A).await;
    world.up(B).await;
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
    presses.observe_trails(vec![a], &states);
    presses.request_trails(None);
    assert!(!presses.refresh.accepts(&old));
    presses.observe_trails(vec![item(A, "words", 2)], &states);
    assert!(presses.refresh.complete(&old));
    assert!(!presses.refresh.accepts(&old));
    assert!(!presses.refresh.queue_successor(&old));
    let fresh = presses.refresh.start().unwrap();
    assert!(!presses.refresh.complete(&old));
    assert!(presses.refresh.complete(&fresh));
    assert!(presses.refresh.accepts(&fresh));
    presses.observe_trails(vec![], &states);
    presses.observe_trails(vec![fresh.placed.clone()], &states);
    assert!(!presses.refresh.accepts(&fresh));
    presses.observe_trails(vec![item(A, "words", 3)], &states);
    assert!(!presses.refresh.queue_successor(&fresh));
    assert!(presses.refresh.start().is_none());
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
    assert!(refresh.queue_successor(&slow));
    assert_eq!(refresh.waiting.len(), 1);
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
    refresh.observe(vec![item(A, "words", 2)], &states);
    assert!(!refresh.queue_successor(&job));
    assert!(refresh.complete(&job));
    refresh.observe(vec![a.clone()], &states);
    refresh.request(|_| true);
    let job = refresh.start().unwrap();
    refresh.observe(vec![item(A, "words", 1)], &states);
    assert!(!refresh.accepts(&job));
    refresh.observe(vec![item(A, "words", 2)], &states);
    assert!(!refresh.queue_successor(&job));
    assert!(refresh.complete(&job));
    refresh.observe(vec![a.clone()], &states);
    refresh.request(|_| true);
    let job = refresh.start().unwrap();
    world.fakes.script("replacement", fake::quiet);
    world.install(A, "replacement", "").await;
    world.up(A).await;
    refresh.observe(vec![a], &world.kernel.plugin_states());
    assert!(!refresh.accepts(&job));
    refresh.observe(vec![item(A, "words", 2)], &world.kernel.plugin_states());
    assert!(!refresh.queue_successor(&job));
    assert!(refresh.complete(&job));
    assert!(refresh.start().is_none());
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
    assert!(refresh.queue_successor(&active[0]));
    assert_eq!(refresh.waiting.len(), 2);
    let next = refresh.start().unwrap();
    assert_eq!(next.placed.plugin.as_ref(), third);
    assert!(refresh.complete(&active[3]));
    let clock = refresh.start().unwrap();
    assert_eq!(clock.placed.revision, 100);
    assert!(!refresh.complete(&active[0]));
    assert!(refresh.complete(&clock));
    world.kernel.close().await;
}

#[tokio::test]
async fn a_newer_snapshot_seen_only_at_completion_schedules_one_follow_up_per_key() {
    let world = installed().await;
    let states = world.kernel.plugin_states();
    let mut presses = Presses::default();
    let both = |revision| vec![item(A, "words", revision), item(B, "words", revision + 1)];
    presses.observe_trails(both(1), &states);
    presses.request_trails(None);
    for revision in (1..=39).step_by(2) {
        let first = presses.refresh.start().unwrap();
        let second = presses.refresh.start().unwrap();
        assert_eq!([first.placed.revision, second.placed.revision], [revision, revision + 1]);
        assert!(presses.refresh.start().is_none());
        presses.observe_trails(both(revision + 2), &states);
        for job in [first, second] {
            assert!(presses.refresh.complete(&job));
            assert!(!presses.refresh.accepts(&job));
            assert!(presses.refresh.queue_successor(&job));
            assert!(presses.refresh.owner(&job.placed).is_none());
        }
        assert_eq!(presses.refresh.waiting.len(), 2);
        assert!(presses.refresh.running.is_empty());
    }
    for revision in [41, 42] {
        let latest = presses.refresh.start().unwrap();
        assert_eq!(latest.placed.revision, revision);
        assert!(presses.refresh.complete(&latest));
        assert!(presses.refresh.accepts(&latest));
        assert!(!presses.refresh.queue_successor(&latest));
    }
    assert!(presses.refresh.start().is_none());
    world.kernel.close().await;
}

#[tokio::test]
async fn stopping_or_rebuilding_prevents_a_late_frame_even_after_more_updates() {
    let world = installed().await;
    let states = world.kernel.plugin_states();
    for rebuild in [false, true] {
        let mut presses = Presses::default();
        presses.observe_trails(vec![item(B, "words", 1)], &states);
        presses.request_trails(None);
        let job = presses.refresh.start().unwrap();
        presses.observe_trails(vec![item(B, "words", 2)], &states);
        presses.request_trails(None);
        if rebuild {
            presses.reset_trails();
        } else {
            presses.refresh.stop(B);
        }
        presses.observe_trails(vec![item(B, "words", 3)], &states);
        presses.request_trails(None);
        assert!(presses.refresh.start().is_none());
        assert!(presses.refresh.complete(&job));
        assert!(!presses.refresh.accepts(&job));
        assert!(!presses.refresh.queue_successor(&job));
        let fresh = presses.refresh.start().unwrap();
        assert_eq!(fresh.placed.revision, 3);
        assert!(presses.refresh.complete(&fresh));
        assert!(presses.refresh.accepts(&fresh));
        assert!(presses.refresh.start().is_none());
    }
    world.kernel.close().await;
}

#[tokio::test]
async fn only_a_valid_unbound_read_can_preview_and_a_current_failure_still_reaches_retry() {
    let world = installed().await;
    let states = world.kernel.plugin_states();
    let broken = |revision| Placed { content: raw(&7).unwrap().into(), ..item(B, "words", revision) };
    let mut refresh = Refresh::default();
    refresh.observe(vec![broken(1)], &states);
    refresh.request(|_| true);
    for (can_preview, successor) in [(true, item(B, "words", 2)), (false, item(B, "words", 3)), (true, broken(4))] {
        let job = refresh.start().unwrap();
        let original = job.placed.clone();
        refresh.observe(vec![successor], &states);
        assert!(refresh.complete(&job));
        let value = read::<Trail>(&original);
        let result = refresh.ready(Decoded { job, can_preview, value });
        if original.revision == 3 {
            let (placed, trail) = result.unwrap();
            assert_eq!(placed.revision, 3);
            assert_eq!(trail.unwrap().name, "3");
            assert!(Arc::ptr_eq(&placed.content, &original.content));
            assert!(refresh.owner(&placed).is_some());
            assert!(refresh.owner(&item(B, "words", 3)).is_none());
        } else {
            assert!(result.is_none());
            assert!(refresh.owner(&original).is_none());
        }
        assert_eq!(refresh.waiting.len(), 1);
    }
    let job = refresh.start().unwrap();
    assert!(refresh.complete(&job));
    let value = read::<Trail>(&job.placed);
    let (placed, trail) = refresh.ready(Decoded { job, can_preview: true, value }).unwrap();
    assert_eq!(placed.revision, 4);
    assert!(trail.is_none());
    assert!(refresh.start().is_none());
    world.kernel.close().await;
}

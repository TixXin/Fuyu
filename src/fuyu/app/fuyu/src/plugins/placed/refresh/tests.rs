use fuyu_api::{Inbound, Outbound, Surface, raw};
use fuyu_view::Trail;
use serde_json::Value;

use super::*;
use crate::{offer::fake, plugins::placed::Presses};

const A: &str = "@a/stable";
const B: &str = "@b/clock";
const MANIFEST: &str = r#"
points = [
    { kind = "island.collapsed/v2", id = "words", title = { zh = "文字", en = "Words" } },
    { kind = "island.collapsed/v2", id = "clock", title = { zh = "时钟", en = "Clock" } }
]
commands = [{ id = "change", title = { zh = "更新", en = "Update" } }]"#;

async fn installed() -> fake::World {
    let world = fake::World::new();
    world.fakes.script("slots", || fake::plain(&[], |message, out| {
        if let Inbound::Command { id, input: Some(Value::String(change)), .. } = message {
            out.said.push(serde_json::from_str(change).unwrap());
            out.done(*id, Value::Null);
        }
        Ok(())
    }));
    world.install(A, "slots", MANIFEST).await;
    world.fakes.node.store(true, std::sync::atomic::Ordering::SeqCst);
    let folder = world.package(B, "1.0.0", "slots", &format!("runtime = \"node\"\n{MANIFEST}"));
    std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    world.kernel.install(folder, false, app_kernel::Patience::User).await.unwrap();
    world.up(A).await;
    world.up(B).await;
    world
}

async fn change(kernel: &Kernel, plugin: &str, message: Outbound) {
    let input = Value::String(serde_json::to_string(&message).unwrap());
    kernel.command(plugin, "change", Some(input)).await.unwrap();
}

fn item(id: &str, tick: u64) -> Outbound {
    Outbound::Put {
        surface: Surface::new(Point::Collapsed, id),
        content: raw(&Trail::new().with_name(tick.to_string())).unwrap(),
    }
}

fn decoded(job: Rc<Source>, can_preview: bool) -> Decoded<Trail> {
    let value = read(&job.placed);
    Decoded { job, can_preview, value }
}

#[tokio::test]
async fn a_conflict_cancels_the_read_even_if_the_same_original_entry_returns() {
    let world = installed().await;
    let kernel = &world.kernel;
    let states = kernel.plugin_states();
    let mut presses = Presses::default();
    change(kernel, B, item("words", 1)).await;
    let second = Surface::new(Point::Collapsed, "words").with_instance(Some("two".into()));
    presses.observe_trails(kernel.placed_trails(), &states);
    presses.request_trails(None);
    let old = presses.refresh.start().unwrap();
    change(kernel, B, Outbound::Put { surface: second.clone(), content: raw(&Trail::new()).unwrap() }).await;
    presses.observe_trails(kernel.placed_trails(), &states);
    assert!(presses.refresh.order.is_empty());
    change(kernel, B, Outbound::Remove { surface: second }).await;
    presses.observe_trails(kernel.placed_trails(), &states);
    presses.request_trails(None);
    assert!(!presses.refresh.accepts(&old));
    change(kernel, B, item("words", 2)).await;
    presses.observe_trails(kernel.placed_trails(), &states);
    assert!(presses.refresh.complete(&old));
    assert!(!presses.refresh.accepts(&old));
    assert!(presses.refresh.ready(decoded(old.clone(), true)).is_none());
    let fresh = presses.refresh.start().unwrap();
    assert!(!presses.refresh.complete(&old));
    assert!(presses.refresh.complete(&fresh));
    assert!(presses.refresh.accepts(&fresh));
    change(kernel, B, Outbound::Remove { surface: fresh.placed.surface.clone() }).await;
    presses.observe_trails(kernel.placed_trails(), &states);
    change(kernel, B, item("words", 3)).await;
    presses.observe_trails(kernel.placed_trails(), &states);
    assert!(!presses.refresh.accepts(&fresh));
    assert!(!presses.refresh.current[&key(&fresh.placed)].follows(&fresh));
    assert!(presses.refresh.start().is_none());
    kernel.close().await;
}

#[tokio::test]
async fn an_unseen_repost_or_conflict_discards_the_first_decode_and_queues_the_survivor() {
    let world = installed().await;
    let kernel = &world.kernel;
    let states = kernel.plugin_states();
    for (plugin, conflict) in [(A, false), (B, false), (A, true), (B, true)] {
        let mut presses = Presses::default();
        change(kernel, plugin, item("words", 1)).await;
        presses.observe_trails(kernel.placed_trails(), &states);
        presses.request_trails(None);
        let old = presses.refresh.start().unwrap();
        if conflict {
            let named = Surface::new(Point::Collapsed, "words").with_instance(Some("other".into()));
            change(kernel, plugin, Outbound::Put { surface: named.clone(), content: raw(&Trail::new()).unwrap() }).await;
            change(kernel, plugin, Outbound::Remove { surface: named }).await;
        } else {
            change(kernel, plugin, Outbound::Remove { surface: old.placed.surface.clone() }).await;
            change(kernel, plugin, item("words", 1)).await;
        }
        let late = decoded(old.clone(), true);
        assert!(presses.refresh.complete(&old));
        presses.observe_trails(kernel.placed_trails(), &states);
        assert!(presses.refresh.ready(late).is_none());
        assert!(presses.refresh.owner(&old.placed).is_none());
        let fresh = presses.refresh.start().unwrap();
        if conflict {
            assert_eq!(fresh.placed.revision, old.placed.revision);
            assert!(Arc::ptr_eq(&fresh.placed.content, &old.placed.content));
        } else {
            assert!(fresh.placed.revision > old.placed.revision);
            assert_eq!(fresh.placed.content.get(), old.placed.content.get());
        }
        assert!(!presses.refresh.complete(&old));
        assert!(presses.refresh.complete(&fresh));
        let (one, value) = presses.refresh.ready(decoded(fresh.clone(), true)).unwrap();
        assert_eq!(value.unwrap().name, "1");
        let bound = presses.refresh.owner(&one).unwrap();
        assert!(bound.stamp.same_presence(&fresh.owner.stamp));
        assert!(!bound.stamp.same_presence(&old.owner.stamp));
        assert!(presses.refresh.start().is_none());
        change(kernel, plugin, Outbound::Remove { surface: one.surface }).await;
    }
    kernel.close().await;
}

#[tokio::test]
async fn only_the_latest_clock_waits_and_the_stable_result_uses_the_new_order() {
    let world = installed().await;
    let kernel = &world.kernel;
    let states = kernel.plugin_states();
    let mut refresh = Refresh::default();
    change(kernel, A, item("words", 1)).await;
    change(kernel, B, item("clock", 2)).await;
    let mut first = kernel.placed_trails();
    first.reverse();
    refresh.observe(first, &states);
    refresh.request(|_| true);
    let slow = refresh.start().unwrap();
    let stable = refresh.start().unwrap();
    for tick in 3..=200 {
        change(kernel, B, item("clock", tick)).await;
        refresh.observe(kernel.placed_trails(), &states);
        refresh.request(|_| true);
        assert!(refresh.start().is_none());
        assert_eq!(refresh.waiting.len(), 1);
    }
    assert!(refresh.complete(&stable));
    assert!(refresh.accepts(&stable));
    assert_eq!(refresh.order, [key(&stable.placed), key(&slow.placed)]);
    assert!(refresh.complete(&slow));
    assert!(!refresh.accepts(&slow));
    assert!(refresh.queue_successor(&slow).unwrap().follows(&slow));
    assert_eq!(refresh.waiting.len(), 1);
    let latest = refresh.start().unwrap();
    assert_eq!(read::<Trail>(&latest.placed).unwrap().name, "200");
    assert!(refresh.complete(&latest));
    assert!(refresh.accepts(&latest));
    assert!(!refresh.accepts(&slow));
    assert!(refresh.start().is_none());
    kernel.close().await;
}

#[tokio::test]
async fn a_matching_key_and_revision_do_not_prove_the_content_instance_or_package() {
    let world = installed().await;
    let kernel = &world.kernel;
    let states = kernel.plugin_states();
    change(kernel, A, item("words", 1)).await;
    let original = kernel.placed_trails();
    let mut refresh = Refresh::default();
    for replace_content in [false, true] {
        refresh.observe(original.clone(), &states);
        refresh.request(|_| true);
        let job = refresh.start().unwrap();
        let mut other = original.clone();
        if replace_content {
            other[0].0.content = raw(&read::<Trail>(&job.placed).unwrap()).unwrap().into();
        } else {
            other[0].0.surface.instance = Some("two".into());
        }
        refresh.observe(other, &states);
        assert!(!refresh.accepts(&job));
        change(kernel, A, item("words", 2)).await;
        refresh.observe(kernel.placed_trails(), &states);
        assert!(!refresh.current[&key(&job.placed)].follows(&job));
        assert!(refresh.complete(&job));
    }
    refresh.observe(original.clone(), &states);
    refresh.request(|_| true);
    let job = refresh.start().unwrap();
    let later = kernel.placed_trails();
    world.fakes.script("replacement", fake::quiet);
    world.install(A, "replacement", MANIFEST).await;
    world.up(A).await;
    refresh.observe(original, &kernel.plugin_states());
    assert!(!refresh.accepts(&job));
    refresh.observe(later, &kernel.plugin_states());
    assert!(!refresh.current[&key(&job.placed)].follows(&job));
    assert!(refresh.complete(&job));
    assert!(refresh.start().is_none());
    kernel.close().await;
}

#[tokio::test]
async fn a_busy_key_cannot_take_the_slot_of_an_older_waiting_neighbour() {
    let world = installed().await;
    let kernel = &world.kernel;
    let third = "@c/third";
    world.install(third, "slots", MANIFEST).await;
    world.up(third).await;
    let states = kernel.plugin_states();
    let mut refresh = Refresh::default();
    for plugin in [A, B] {
        change(kernel, plugin, item("clock", 1)).await;
        change(kernel, plugin, item("words", 2)).await;
    }
    change(kernel, third, item("words", 5)).await;
    refresh.observe(kernel.placed_trails(), &states);
    refresh.request(|_| true);
    let active: Vec<_> = std::iter::from_fn(|| refresh.start()).collect();
    assert_eq!(active.len(), 4);
    for tick in 6..=100 {
        change(kernel, A, item("clock", tick)).await;
        refresh.observe(kernel.placed_trails(), &states);
        refresh.request(|_| true);
        assert!(refresh.start().is_none());
    }
    assert_eq!(refresh.waiting.len(), 2);
    assert!(refresh.complete(&active[0]));
    assert!(refresh.queue_successor(&active[0]).unwrap().follows(&active[0]));
    assert_eq!(refresh.waiting.len(), 2);
    let next = refresh.start().unwrap();
    assert_eq!(next.placed.plugin.as_ref(), third);
    assert!(refresh.complete(&active[3]));
    let clock = refresh.start().unwrap();
    assert_eq!(read::<Trail>(&clock.placed).unwrap().name, "100");
    assert!(!refresh.complete(&active[0]));
    assert!(refresh.complete(&clock));
    kernel.close().await;
}

#[tokio::test]
async fn a_newer_snapshot_seen_only_at_completion_schedules_one_follow_up_per_key() {
    let world = installed().await;
    let kernel = &world.kernel;
    let states = kernel.plugin_states();
    let mut presses = Presses::default();
    change(kernel, A, item("words", 1)).await;
    change(kernel, B, item("words", 2)).await;
    presses.observe_trails(kernel.placed_trails(), &states);
    presses.request_trails(None);
    for tick in (1..=39).step_by(2) {
        let first = presses.refresh.start().unwrap();
        let second = presses.refresh.start().unwrap();
        assert_eq!(read::<Trail>(&first.placed).unwrap().name, tick.to_string());
        assert_eq!(read::<Trail>(&second.placed).unwrap().name, (tick + 1).to_string());
        assert!(presses.refresh.start().is_none());
        change(kernel, A, item("words", tick + 2)).await;
        change(kernel, B, item("words", tick + 3)).await;
        presses.observe_trails(kernel.placed_trails(), &states);
        for job in [first, second] {
            assert!(presses.refresh.complete(&job));
            assert!(!presses.refresh.accepts(&job));
            assert!(presses.refresh.queue_successor(&job).unwrap().follows(&job));
            assert!(presses.refresh.owner(&job.placed).is_none());
        }
        assert_eq!(presses.refresh.waiting.len(), 2);
        assert!(presses.refresh.running.is_empty());
    }
    for name in ["41", "42"] {
        let latest = presses.refresh.start().unwrap();
        assert_eq!(read::<Trail>(&latest.placed).unwrap().name, name);
        assert!(presses.refresh.complete(&latest));
        assert!(presses.refresh.accepts(&latest));
        assert!(presses.refresh.queue_successor(&latest).is_none());
    }
    assert!(presses.refresh.start().is_none());
    kernel.close().await;
}

#[tokio::test]
async fn stopping_or_rebuilding_prevents_a_late_frame_even_after_more_updates() {
    let world = installed().await;
    let kernel = &world.kernel;
    let states = kernel.plugin_states();
    for rebuild in [false, true] {
        let mut presses = Presses::default();
        change(kernel, B, item("words", 1)).await;
        presses.observe_trails(kernel.placed_trails(), &states);
        presses.request_trails(None);
        let job = presses.refresh.start().unwrap();
        change(kernel, B, item("words", 2)).await;
        presses.observe_trails(kernel.placed_trails(), &states);
        presses.request_trails(None);
        if rebuild {
            presses.reset_trails();
        } else {
            presses.refresh.stop(B);
        }
        change(kernel, B, item("words", 3)).await;
        presses.observe_trails(kernel.placed_trails(), &states);
        presses.request_trails(None);
        assert!(presses.refresh.start().is_none());
        assert!(presses.refresh.complete(&job));
        assert!(!presses.refresh.accepts(&job));
        assert!(presses.refresh.ready(decoded(job, true)).is_none());
        let fresh = presses.refresh.start().unwrap();
        assert_eq!(read::<Trail>(&fresh.placed).unwrap().name, "3");
        assert!(presses.refresh.complete(&fresh));
        assert!(presses.refresh.accepts(&fresh));
        assert!(presses.refresh.start().is_none());
    }
    kernel.close().await;
}

#[tokio::test]
async fn only_a_valid_unbound_read_can_preview_and_a_current_failure_still_reaches_retry() {
    let world = installed().await;
    let kernel = &world.kernel;
    let states = kernel.plugin_states();
    let broken = || Outbound::Put { surface: Surface::new(Point::Collapsed, "words"), content: raw(&7).unwrap() };
    let mut refresh = Refresh::default();
    change(kernel, B, broken()).await;
    refresh.observe(kernel.placed_trails(), &states);
    refresh.request(|_| true);
    for (can_preview, successor, shown) in [
        (true, item("words", 2), false),
        (false, item("words", 3), false),
        (true, broken(), true),
    ] {
        let job = refresh.start().unwrap();
        let original = job.placed.clone();
        let stamp = job.owner.stamp.clone();
        change(kernel, B, successor).await;
        refresh.observe(kernel.placed_trails(), &states);
        assert!(refresh.complete(&job));
        let result = refresh.ready(decoded(job, can_preview));
        if shown {
            let (placed, trail) = result.unwrap();
            assert_eq!(placed.revision, original.revision);
            assert_eq!(trail.unwrap().name, "3");
            assert!(Arc::ptr_eq(&placed.content, &original.content));
            let owner = refresh.owner(&placed).unwrap();
            assert!(owner.stamp.same_action(&stamp));
            assert!(!owner.stamp.same_action(&kernel.placed_trails()[0].1));
            let mut copy = placed;
            copy.content = raw(&read::<Trail>(&original).unwrap()).unwrap().into();
            assert!(refresh.owner(&copy).is_none());
        } else {
            assert!(result.is_none());
            assert!(refresh.owner(&original).is_none());
        }
        assert_eq!(refresh.waiting.len(), 1);
    }
    let job = refresh.start().unwrap();
    assert!(refresh.complete(&job));
    let (placed, trail) = refresh.ready(decoded(job, true)).unwrap();
    assert!(Arc::ptr_eq(&placed.content, &kernel.placed_trails()[0].0.content));
    assert!(trail.is_none());
    assert!(refresh.start().is_none());
    kernel.close().await;
}

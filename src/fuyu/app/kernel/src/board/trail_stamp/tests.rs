use std::sync::{Arc, atomic::Ordering};

use fuyu_api::{
    Inbound, Outbound, Point, Surface, raw,
    view::{self, Action, Trail},
};
use serde_json::{Value, json, value::RawValue};

use super::{Board, Kernel, Placed, TrailStamp};
use crate::{Patience, fake::{self, World}};

const RUST: &str = "@sample/rust";
const NODE: &str = "@sample/node";
const MANIFEST: &str = r#"
points = [{ kind = "island.collapsed/v2", id = "job", title = { zh = "进度", en = "Progress" } }]
commands = [{ id = "publish", title = { zh = "发布", en = "Publish" } }]"#;

fn job() -> Surface {
    Surface::new(Point::Collapsed, "job")
}

fn trail(on: Action) -> Trail {
    Trail::new().with_name("进度".into()).with_text("开始".into()).with_on(on)
}

fn put(surface: &Surface, item: &Trail) -> Outbound {
    Outbound::Put { surface: surface.clone(), content: raw(item).unwrap() }
}

fn remove(surface: &Surface) -> Outbound {
    Outbound::Remove { surface: surface.clone() }
}

async fn plugins() -> World {
    let world = World::new();
    world.fakes.script("progress", || fake::plain(&[], |message, out| {
        if let Inbound::Command { id, input: Some(Value::String(batch)), .. } = message {
            out.said.extend(serde_json::from_str::<Vec<Outbound>>(batch).unwrap());
            out.done(*id, Value::Null);
        }
        Ok(())
    }));
    world.install(RUST, "progress", MANIFEST).await;
    world.fakes.node.store(true, Ordering::SeqCst);
    let folder = world.package(NODE, "1.0.0", "progress", &format!("runtime = \"node\"\n{MANIFEST}"));
    std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(RUST).await;
    world.up(NODE).await;
    world
}

async fn publish(kernel: &Kernel, plugin: &str, batch: &[Outbound]) {
    let input = Value::String(serde_json::to_string(batch).unwrap());
    kernel.command(plugin, "publish", Some(input)).await.unwrap();
}

fn unique(kernel: &Kernel, plugin: &str) -> (Placed, TrailStamp) {
    let mut rows = kernel.placed_trails().into_iter().filter(|(one, _)| one.plugin.as_ref() == plugin);
    let pair = rows.next().unwrap();
    assert!(rows.next().is_none());
    assert!(pair.1.is_unique());
    pair
}

fn interrupted(before: &TrailStamp, after: &TrailStamp) {
    assert!(!before.same_presence(after));
    assert!(!before.same_action(after));
}

#[tokio::test(start_paused = true)]
async fn rust_and_node_sdk_ticks_keep_the_action_but_unobserved_round_trips_do_not() {
    let world = plugins().await;
    let k = &world.kernel;
    let at = job();
    for plugin in [RUST, NODE] {
        for (a, b) in [
            (Action::of(&false), Action::of(&0)),
            (Action::of(&0), Action::default()),
            (Action::default(), Action::of(&false)),
        ] {
            let first = trail(a);
            let tick = first.clone()
                .with_name("下载中".into())
                .with_icon(Some(view::IconSource::Name("cloud".into())))
                .with_text("一半".into())
                .with_progress(Some(view::Amount::Value(0.5)));
            publish(k, plugin, &[put(&at, &first)]).await;
            let (old, held) = unique(k, plugin);
            publish(k, plugin, &[put(&at, &tick), put(&at, &first), put(&at, &tick)]).await;
            let (latest, current) = unique(k, plugin);
            assert!(latest.revision > old.revision);
            assert_eq!(serde_json::from_str::<Trail>(latest.content.get()).unwrap(), tick);
            assert!(held.same_presence(&current));
            assert!(held.same_action(&current));

            publish(k, plugin, &[put(&at, &trail(b)), put(&at, &tick)]).await;
            let (back, changed) = unique(k, plugin);
            assert_eq!(back.content.get(), latest.content.get());
            assert!(current.same_presence(&changed));
            assert!(!current.same_action(&changed));

            publish(k, plugin, &[remove(&at), put(&at, &tick)]).await;
            let (again, reposted) = unique(k, plugin);
            assert_eq!(again.surface, back.surface);
            assert_eq!(again.content.get(), back.content.get());
            interrupted(&changed, &reposted);
        }
    }
    k.close().await;
}

#[tokio::test(start_paused = true)]
async fn node_sdk_conflicts_break_the_binding_even_when_the_original_revision_survives() {
    let world = plugins().await;
    let k = &world.kernel;
    let plain = job();
    let named = job().with_instance(Some("one#two".into()));
    let item = trail(Action::of(&"go"));
    publish(k, RUST, &[put(&plain, &item)]).await;
    let (_, other) = unique(k, RUST);
    publish(k, NODE, &[put(&plain, &item)]).await;
    let (first, held) = unique(k, NODE);
    interrupted(&other, &held);

    publish(k, NODE, &[put(&named, &item), remove(&named)]).await;
    let (same, restored) = unique(k, NODE);
    assert_eq!(same.revision, first.revision);
    assert!(Arc::ptr_eq(&same.content, &first.content));
    interrupted(&held, &restored);

    publish(k, NODE, &[put(&named, &item), remove(&plain)]).await;
    let (next, survivor) = unique(k, NODE);
    assert_eq!(next.surface, named);
    interrupted(&restored, &survivor);
    publish(k, NODE, &[put(&plain, &item), remove(&named), put(&named, &item), remove(&plain)]).await;
    let (back, replaced) = unique(k, NODE);
    assert_eq!(back.surface, named);
    interrupted(&survivor, &replaced);

    let stop = trail(Action::of(&"stop"));
    publish(k, NODE, &[put(&plain, &item), put(&named, &stop)]).await;
    let stamped = k.placed_trails();
    let placed = k.placed(Point::Collapsed);
    assert_eq!(stamped.len(), 3);
    assert_eq!(placed.len(), stamped.len());
    for ((one, stamp), old) in stamped.iter().zip(placed) {
        assert_eq!(one.plugin, old.plugin);
        assert_eq!(one.surface, old.surface);
        assert_eq!(one.revision, old.revision);
        assert_eq!(one.by_user, old.by_user);
        assert!(Arc::ptr_eq(&one.content, &old.content));
        if one.plugin.as_ref() == NODE {
            assert!(!stamp.is_unique());
            interrupted(stamp, stamp);
            interrupted(&replaced, stamp);
        } else {
            assert!(other.same_presence(stamp));
            assert!(other.same_action(stamp));
        }
    }
    publish(k, NODE, &[remove(&plain)]).await;
    let (last, recovered) = unique(k, NODE);
    assert_eq!(last.surface, named);
    interrupted(&replaced, &recovered);
    publish(k, NODE, &[put(&named, &stop.with_text("更新".into()))]).await;
    let (_, tick) = unique(k, NODE);
    assert!(recovered.same_presence(&tick));
    assert!(recovered.same_action(&tick));
    k.close().await;
}

fn body(item: &impl serde::Serialize) -> Arc<RawValue> {
    raw(item).unwrap().into()
}

fn at(board: &Board, plugin: &str, surface: &Surface) -> (Placed, TrailStamp) {
    board.placed_trails().into_iter()
        .find(|(one, _)| one.plugin.as_ref() == plugin && one.surface == *surface)
        .unwrap()
}

#[test]
fn host_rejecting_a_third_slot_and_writing_other_keys_cannot_interrupt_the_first() {
    let board = Board::default();
    let plugin = Arc::<str>::from(NODE);
    let first = job().with_instance(Some("one#two".into()));
    let second = Surface::new(Point::Collapsed, "job#one").with_instance(Some("two".into()));
    let item = body(&trail(Action::of(&"go")));
    board.put(&plugin, &first, item.clone(), 1, false).unwrap();
    let (old, held) = at(&board, NODE, &first);
    board.put(&plugin, &second, item.clone(), 1, false).unwrap();
    assert!(board.put(&plugin, &job(), item.clone(), 1, false).is_err());
    assert_eq!(board.remove(&plugin, &job()), None);
    let line = Surface::new(Point::Line, "job");
    board.put(&plugin, &line, body(&view::Line::new()), 1, false).unwrap();
    for n in 0..4 {
        board.put(&Arc::from(RUST), &job(), body(&trail(Action::of(&n))), 1, false).unwrap();
    }
    let (unchanged, now) = at(&board, NODE, &first);
    let (_, separate) = at(&board, NODE, &second);
    assert_eq!(board.placed_trails().len(), 3);
    assert_eq!(board.at(Point::Line).len(), 1);
    assert_eq!(unchanged.revision, old.revision);
    assert!(held.same_presence(&now));
    assert!(held.same_action(&now));
    assert!(separate.is_unique());
    interrupted(&held, &separate);
    assert!(board.remove(&plugin, &second).is_some());
    let tick = trail(Action::of(&"go")).with_text("完成".into());
    board.put(&Arc::from(NODE), &first, body(&tick), 2, true).unwrap();
    let (new, fresh) = at(&board, NODE, &first);
    assert!(new.by_user);
    assert!(held.same_presence(&fresh));
    assert!(held.same_action(&fresh));
}

#[test]
fn host_still_and_keep_preserve_the_slot_but_dropping_and_reposting_it_does_not() {
    let board = Board::default();
    let plugin = Arc::<str>::from(RUST);
    let item = body(&trail(Action::of(&"go")));
    board.put(&plugin, &job(), item.clone(), 1, false).unwrap();
    let (first, held) = at(&board, RUST, &job());
    assert!(board.still(&plugin, &job(), &item, 2, None));
    let different = body(&trail(Action::of(&"stop")));
    assert!(!board.still(&plugin, &job(), &different, 3, None));
    assert!(board.drop_older(RUST, 2, &|_| false).is_empty());
    assert!(board.drop_older(RUST, 3, &|surface| surface == &job()).is_empty());
    let (kept, current) = at(&board, RUST, &job());
    assert_eq!(kept.revision, first.revision);
    assert!(held.same_presence(&current));
    assert!(held.same_action(&current));

    assert_eq!(board.drop_older(RUST, 3, &|_| false), [job()]);
    board.put(&plugin, &job(), item, 3, false).unwrap();
    let (_, fresh) = at(&board, RUST, &job());
    interrupted(&current, &fresh);
    assert!(board.remove(&plugin, &job()).is_some());
    assert!(board.placed_trails().is_empty());
}

#[test]
fn host_cleanup_starts_a_new_binding_for_either_survivor_of_a_conflict() {
    let plugin = Arc::<str>::from(NODE);
    let plain = job();
    let named = job().with_instance(Some(String::new()));
    let item = body(&trail(Action::of(&0)));
    for (survivor, dropped) in [(&plain, &named), (&named, &plain)] {
        let board = Board::default();
        board.put(&plugin, &plain, item.clone(), 1, false).unwrap();
        let (_, held) = at(&board, NODE, &plain);
        board.put(&plugin, &named, item.clone(), 1, false).unwrap();
        assert!(board.still(&plugin, survivor, &item, 2, None));
        assert_eq!(board.drop_older(NODE, 2, &|_| false), std::slice::from_ref(dropped));
        let (_, fresh) = at(&board, NODE, survivor);
        assert!(fresh.is_unique());
        interrupted(&held, &fresh);
        board.put(&plugin, survivor, item.clone(), 2, false).unwrap();
        let (_, next) = at(&board, NODE, survivor);
        assert!(fresh.same_presence(&next));
        assert!(fresh.same_action(&next));
    }
}

#[test]
fn host_unreadable_trails_are_never_a_continuous_empty_or_inherited_action() {
    let board = Board::default();
    let plugin = Arc::<str>::from(RUST);
    for on in [Action::default(), Action::of(&false)] {
        let item = trail(on.clone());
        let valid = body(&item);
        let too_late = view::Sung::new(view::timed_line(0, "字"), view::Playhead::At(1 << 53));
        let too_long = item.clone().with_text("x".repeat(view::BYTE_LIMIT));
        for broken in [
            body(&json!({"on": on})),
            body(&json!({"name": "进度", "on": false})),
            body(&json!({"name": "进度", "on": null})),
            body(&json!({"name": "进度", "on": on, "text": 42})),
            body(&item.clone().with_sung(Some(too_late))),
            body(&too_long),
        ] {
            board.put(&plugin, &job(), valid.clone(), 1, false).unwrap();
            let (_, before) = at(&board, RUST, &job());
            board.put(&plugin, &job(), broken, 1, false).unwrap();
            board.put(&plugin, &job(), valid.clone(), 1, false).unwrap();
            let (_, restored) = at(&board, RUST, &job());
            assert!(before.same_presence(&restored));
            assert!(!before.same_action(&restored));
        }
    }

    let bad = body(&trail(Action::new("[".into())));
    board.put(&plugin, &job(), bad.clone(), 1, false).unwrap();
    let (_, before) = at(&board, RUST, &job());
    board.put(&plugin, &job(), bad, 1, false).unwrap();
    let (_, after) = at(&board, RUST, &job());
    assert!(before.same_presence(&after));
    assert!(!before.same_action(&after));
}

#[test]
fn host_compares_encoded_actions_exactly_and_keeps_a_missing_on_equal_to_an_empty_on() {
    let board = Board::default();
    let plugin = Arc::<str>::from(RUST);
    let post = |on| {
        board.put(&plugin, &job(), body(&trail(on)), 1, false).unwrap();
    };
    post(Action::default());
    let (_, missing) = at(&board, RUST, &job());
    let empty = body(&json!({"name": "进度", "on": ""}));
    board.put(&plugin, &job(), empty, 1, false).unwrap();
    let (_, explicit) = at(&board, RUST, &job());
    assert!(missing.same_action(&explicit));

    let compact = Action::of(&json!({"id": 1}));
    post(compact.clone());
    let (_, before) = at(&board, RUST, &job());
    post(Action::new(r#"{ "id": 1 }"#.into()));
    post(compact);
    let (_, after) = at(&board, RUST, &job());
    assert!(before.same_presence(&after));
    assert!(!before.same_action(&after));
}

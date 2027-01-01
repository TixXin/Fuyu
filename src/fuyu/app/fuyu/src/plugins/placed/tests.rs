use std::{rc::Rc, sync::atomic::Ordering};

use app_kernel::{Patience, Why};
use app_kit::{Motion, Spec, Theme};
use app_shell_core::{
    arbiter::desk::Desk,
    bar::items::{Placement, Zone, ids_in_more, ids_in_zone},
    open::session::OpenedBy,
    settings::IslandSettings,
};
use app_shell_ui::{BarLayout, Deed, Host, Island, Room, TrailReply, TrailTarget};
use fuyu_api::{Closed, Inbound, Outbound, Point, Surface, raw};
use fuyu_view::{Action, Line, Span, Trail};
use gpui::{SharedString, TestAppContext, WindowHandle};
use serde_json::{Value, json};
use tokio::runtime::{Builder, Runtime};

use super::{At, Bridge, Msg};
use crate::offer::fake;

const RUST: &str = "@a/basic";
const NODE: &str = "@b/multi";
const BASIC: &str = "@a/basic#words";
const MULTI: &str = "@b/multi#words";
const PAGE: &str = "@b/multi#main";
const POINTS: [Point; 2] = [Point::Collapsed, Point::Line];
const MANIFEST: &str = r#"
points = [
    { kind = "island.page/v2", id = "main", title = { zh = "主页", en = "Home" } },
    { kind = "island.line/v2", id = "words", title = { zh = "消息", en = "Line" } },
    { kind = "island.collapsed/v2", id = "words", title = { zh = "收起条", en = "Trail" } }
]
commands = [{ id = "change", title = { zh = "更改", en = "Change" } }]"#;

fn script() -> fake::Act {
    fake::plain(&[], |message, out| {
        if let Inbound::Command { id, input, .. } = message {
            if let Some(input) = input {
                let surface = serde_json::from_value(input["surface"].clone()).unwrap();
                let content = &input["content"];
                out.said.push(if content.is_null() {
                    Outbound::Remove { surface }
                } else {
                    Outbound::Put { surface, content: raw(content).unwrap() }
                });
            }
            out.done(*id, Value::Null);
        }
        Ok(())
    })
}

fn slot(point: Point, instance: &str) -> Surface {
    Surface::new(point, "words").with_instance((!instance.is_empty()).then(|| instance.to_owned()))
}

fn view(point: Point, text: &str, action: &str) -> Value {
    let on = if action.is_empty() { Action::default() } else { Action::of(&action) };
    match point {
        Point::Collapsed => json!(Trail::new().with_name("item".into()).with_text(text.into()).with_on(on)),
        Point::Line => json!(Line::new().with_spans(vec![Span::new(text)]).with_on(on)),
        _ => unreachable!(),
    }
}

fn saved() -> Vec<Placement> {
    vec![
        Placement { in_more: true, ..Placement::new(MULTI, Zone::Right) },
        Placement::new(BASIC, Zone::Right),
    ]
}

fn without_page() -> String {
    MANIFEST.lines().filter(|line| !line.contains("island.page/v2")).collect::<Vec<_>>().join("\n")
}

struct Rig {
    bridge: Rc<Bridge>,
    island: WindowHandle<Island>,
    world: fake::World,
    runtime: Runtime,
}

impl Rig {
    fn new(cx: &mut TestAppContext) -> Self {
        Self::with_manifest(cx, MANIFEST)
    }

    fn with_manifest(cx: &mut TestAppContext, manifest: &str) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::new();
            world.fakes.script("slots", script);
            world.install(RUST, "slots", manifest).await;
            world.fakes.node.store(true, Ordering::SeqCst);
            let folder = world.package(NODE, "1.0.0", "slots", &format!("runtime = \"node\"\n{manifest}"));
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
            world.kernel.install(folder, false, Patience::User).await.unwrap();
            world.up(RUST).await;
            world.up(NODE).await;
            world
        });
        let (bridge, _) = Bridge::new(true);
        bridge.kernel.replace(Some(world.kernel.clone()));
        cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
        let host = bridge.clone();
        let settings = IslandSettings { bar_items: saved(), ..IslandSettings::default() };
        let island = cx.add_window(move |_, _| {
            Island::new(host, settings, Desk::default(), Room { width: 1000.0, height: 700.0 })
        });
        Self { bridge, island, world, runtime }
    }

    fn change(&self, plugin: &str, surface: &Surface, content: Value) {
        let input = json!({ "surface": surface, "content": content });
        self.runtime.block_on(self.world.kernel.command(plugin, "change", Some(input))).unwrap();
    }

    fn draw(&self, cx: &mut TestAppContext) -> BarLayout {
        self.island.update(cx, |_, _, cx| {
            self.bridge.read_all(Point::Collapsed, Bridge::trails, cx);
            self.bridge.read_all(Point::Line, Bridge::lines, cx);
        }).unwrap();
        cx.run_until_parked();
        self.island.update(cx, |island, _, _| island.bar_layout()).unwrap()
    }

    fn paint_line(&self, cx: &mut TestAppContext) {
        self.draw(cx);
        cx.executor().advance_clock(Motion::STANDARD.base);
        for _ in 0..2 {
            self.island.update(cx, |_, window, _| window.refresh()).unwrap();
            cx.run_until_parked();
        }
    }

    fn held(&self, cx: &mut TestAppContext, key: &str) -> TrailTarget {
        self.island.update(cx, |island, _, _| island.trail_target(key)).unwrap().unwrap()
    }

    fn release(&self, cx: &mut TestAppContext, target: &TrailTarget) -> TrailReply {
        cx.update(|cx| self.bridge.try_trail(target, cx))
    }

    fn press(&self, cx: &mut TestAppContext, point: Point, key: &'static str) {
        self.island.update(cx, |island, _, cx| match point {
            Point::Collapsed => {
                if let Some(target) = island.trail_target(key) {
                    self.bridge.try_trail(&target, cx);
                }
            }
            Point::Line => self.bridge.line_pressed(&key.into(), cx),
            _ => unreachable!(),
        }).unwrap();
    }

    fn heard(&self, plugin: &str) -> Vec<Inbound> {
        self.runtime.block_on(self.world.kernel.command(plugin, "change", None)).unwrap();
        fake::lock(&self.world.fakes.heard).iter()
            .filter(|(owner, _)| owner.as_ref() == plugin)
            .map(|(_, text)| serde_json::from_str(text).unwrap())
            .collect()
    }

    fn acts(&self, plugin: &str) -> Vec<(Surface, Action)> {
        self.heard(plugin).into_iter().filter_map(|message| match message {
            Inbound::Act { surface, act, .. } => Some((surface, act.action)),
            _ => None,
        }).collect()
    }

    fn retries(&self) -> Vec<At> {
        let mut messages = self.bridge.messages.borrow_mut();
        let mut retries = Vec::new();
        while let Ok(message) = messages.as_mut().unwrap().try_recv() {
            if let Msg::RetryView(at) = message {
                retries.push(at);
            }
        }
        retries
    }

    fn finish(self, cx: &mut TestAppContext) {
        self.island.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}

#[gpui::test]
fn the_same_id_on_the_bar_in_more_and_on_a_line_keeps_each_owner(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    for point in POINTS {
        rig.change(RUST, &slot(point, ""), view(point, "plain", "basic"));
        rig.change(NODE, &slot(point, "one#two"), view(point, "first", "retry-view"));
    }
    let layout = rig.draw(cx);
    assert_eq!(layout.saved, saved());
    assert_eq!(ids_in_zone(&layout.items, Zone::Right, &layout.offered), [BASIC]);
    assert_eq!(ids_in_more(&layout.items, &layout.offered), [MULTI]);
    cx.update(|cx| rig.bridge.told(Deed::TrailPressed { key: MULTI.into() }, cx));
    for point in POINTS {
        rig.press(cx, point, BASIC);
        rig.press(cx, point, MULTI);
    }
    assert_eq!(rig.acts(RUST), POINTS.map(|point| (slot(point, ""), Action::of(&"basic"))));
    assert_eq!(rig.acts(NODE), POINTS.map(|point| (slot(point, "one#two"), Action::of(&"retry-view"))));
    assert!(rig.retries().is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn a_pageless_trail_changes_its_hint_and_binding_with_the_action(cx: &mut TestAppContext) {
    let rig = Rig::with_manifest(cx, &without_page());
    let point = Point::Collapsed;
    let surface = slot(point, "");
    let show = |cx: &mut TestAppContext, action: &str| {
        rig.change(RUST, &surface, view(point, "same", action));
        rig.draw(cx);
        let target = rig.held(cx, BASIC);
        assert_eq!(target.page(), None);
        target
    };

    let display = show(cx, "");
    assert!(!display.id().interactive());
    rig.change(NODE, &slot(point, "one"), view(point, "other", ""));
    rig.draw(cx);
    let other = rig.held(cx, MULTI);
    for (plugin, target) in [(RUST, &display), (NODE, &other)] {
        assert!(!target.id().interactive());
        assert_eq!(target.page(), None);
        assert_eq!(rig.release(cx, target), TrailReply::Rejected);
        rig.draw(cx);
        assert_eq!(&rig.held(cx, target.key().as_ref()), target);
        assert!(rig.acts(plugin).is_empty());
    }
    let button = show(cx, "go");
    assert!(button.id().interactive());
    assert_ne!(button.id(), display.id());
    assert_eq!(rig.release(cx, &display), TrailReply::Rejected);
    let plain = show(cx, "");
    assert!(!plain.id().interactive());
    assert_ne!(plain.id(), button.id());
    assert_ne!(plain.id(), display.id());
    assert_eq!(rig.release(cx, &button), TrailReply::Rejected);
    assert_eq!(rig.release(cx, &plain), TrailReply::Rejected);
    let current = show(cx, "go");
    assert!(current.id().interactive());
    assert_eq!(rig.release(cx, &button), TrailReply::Rejected);
    assert!(rig.acts(RUST).is_empty());
    assert!(rig.retries().is_empty());
    assert_eq!(rig.release(cx, &current), TrailReply::Accepted);
    assert_eq!(rig.acts(RUST), [(surface, Action::of(&"go"))]);
    rig.finish(cx);
}

#[gpui::test]
fn a_held_trail_survives_the_clock_but_not_a_round_trip_between_actions_or_instances(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let point = Point::Collapsed;
    let a = slot(point, "one#two");
    let b = slot(point, "two");
    let original = view(point, "first", "go");
    rig.change(NODE, &a, original.clone());
    rig.draw(cx);
    let held = rig.held(cx, MULTI);
    assert!(held.id().interactive());
    assert_eq!(held.page(), None);
    let mut tick = view(point, "second", "go");
    tick["time"] = json!(fuyu_view::Clock::Held(500));
    tick["progress"] = json!(fuyu_view::Amount::Value(0.5));
    rig.change(NODE, &a, tick);
    rig.draw(cx);
    assert_eq!(rig.held(cx, MULTI), held);
    assert!(rig.acts(NODE).is_empty());
    assert_eq!(rig.release(cx, &held), TrailReply::Accepted);
    for next in [view(point, "first", "other"), view(point, "first", "")] {
        let before = rig.held(cx, MULTI);
        rig.change(NODE, &a, next);
        rig.draw(cx);
        let during = rig.held(cx, MULTI);
        assert_eq!(rig.release(cx, &before), TrailReply::Rejected);
        rig.change(NODE, &a, original.clone());
        rig.draw(cx);
        assert_eq!(rig.release(cx, &during), TrailReply::Rejected);
        assert_eq!(rig.release(cx, &before), TrailReply::Rejected);
    }
    let before = rig.held(cx, MULTI);
    rig.change(NODE, &a, Value::Null);
    rig.change(NODE, &b, original.clone());
    rig.draw(cx);
    rig.change(NODE, &b, Value::Null);
    rig.change(NODE, &a, original);
    rig.draw(cx);
    assert_eq!(rig.release(cx, &before), TrailReply::Rejected);
    assert_eq!(rig.acts(NODE), [(a, Action::of(&"go"))]);
    rig.finish(cx);
}

#[gpui::test]
fn a_superseded_change_or_withdrawal_breaks_the_original_binding(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let point = Point::Collapsed;
    let a = slot(point, "a");
    let original = view(point, "first", "go");
    rig.change(NODE, &a, original.clone());
    rig.draw(cx);
    for next in [view(point, "first", "stop"), Value::Null] {
        let held = rig.held(cx, MULTI);
        rig.change(NODE, &a, next);
        rig.island.update(cx, |_, _, cx| {
            rig.bridge.read_all(point, Bridge::trails, cx);
            rig.change(NODE, &a, original.clone());
            assert_eq!(rig.bridge.try_trail(&held, cx), TrailReply::Rejected);
        }).unwrap();
        rig.draw(cx);
        assert_ne!(rig.held(cx, MULTI).id(), held.id());
        assert_eq!(rig.release(cx, &held), TrailReply::Rejected);
    }
    assert!(rig.acts(NODE).is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn replacing_the_same_version_or_disabling_it_invalidates_the_held_trail(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let point = Point::Collapsed;
    let surface = slot(point, "");
    rig.change(RUST, &surface, view(point, "first", "go"));
    rig.draw(cx);
    let held = rig.held(cx, BASIC);
    rig.world.fakes.script("again", || {
        let mut run = script();
        Box::new(move |message, out| {
            if matches!(message, Inbound::Start(_)) {
                let point = Point::Collapsed;
                let content = raw(&view(point, "first", "go")).unwrap();
                out.said.push(Outbound::Put { surface: slot(point, ""), content });
            }
            run(message, out)
        })
    });
    rig.runtime.block_on(rig.world.install(RUST, "again", MANIFEST));
    rig.runtime.block_on(rig.world.up(RUST));
    assert_eq!(rig.release(cx, &held), TrailReply::Rejected);
    rig.island.update(cx, |_, _, cx| rig.bridge.refresh_trails(&app_kernel::News::Plugins, cx)).unwrap();
    cx.run_until_parked();
    let current = rig.held(cx, BASIC);
    assert_ne!(current.id(), held.id());
    assert_eq!(rig.release(cx, &current), TrailReply::Accepted);
    assert_eq!(rig.acts(RUST), [(surface, Action::of(&"go"))]);
    rig.runtime.block_on(rig.world.kernel.turn_off(RUST, Why::User)).unwrap();
    assert_eq!(rig.release(cx, &current), TrailReply::Rejected);
    rig.finish(cx);
}

#[gpui::test]
fn only_the_new_binding_can_open_a_changed_default_page(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let point = Point::Collapsed;
    let put = || rig.change(RUST, &slot(point, "one#two"), view(point, "first", ""));
    put();
    rig.draw(cx);
    let held = rig.held(cx, BASIC);
    assert!(held.id().interactive());
    assert_eq!(held.page().unwrap().as_ref(), "@a/basic#main");
    let changed = MANIFEST.replace("id = \"main\"", "id = \"second\"");
    rig.runtime.block_on(rig.world.install(RUST, "slots", &changed));
    rig.runtime.block_on(rig.world.up(RUST));
    put();
    rig.draw(cx);
    let current = rig.held(cx, BASIC);
    assert!(current.id().interactive());
    assert_ne!(current.id(), held.id());
    assert_eq!(rig.release(cx, &held), TrailReply::Rejected);
    assert_eq!(rig.release(cx, &current), TrailReply::Open("@a/basic#second".into()));
    rig.runtime.block_on(rig.world.install(RUST, "slots", &without_page()));
    rig.runtime.block_on(rig.world.up(RUST));
    put();
    assert_eq!(rig.release(cx, &current), TrailReply::Rejected);
    rig.draw(cx);
    let plain = rig.held(cx, BASIC);
    assert!(!plain.id().interactive());
    assert_eq!(plain.page(), None);
    assert_eq!(rig.release(cx, &current), TrailReply::Rejected);
    assert!(rig.acts(RUST).is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn conflicts_remove_the_whole_group_without_forgetting_more_or_blocking_other_keys(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    for point in POINTS {
        rig.change(RUST, &slot(point, ""), view(point, "plain", "basic"));
        rig.change(NODE, &slot(point, ""), view(point, "first", "same"));
        let action = if point == Point::Line { "same" } else { "" };
        rig.change(NODE, &slot(point, "second"), view(point, "second", action));
    }
    let layout = rig.draw(cx);
    assert_eq!(layout.saved, saved());
    assert_eq!(layout.offered.len(), 1);
    assert_eq!(layout.offered[0].id, BASIC);
    assert!(ids_in_more(&layout.items, &layout.offered).is_empty());
    for point in POINTS {
        rig.press(cx, point, MULTI);
        rig.press(cx, point, BASIC);
        rig.change(NODE, &slot(point, ""), Value::Null);
        rig.press(cx, point, MULTI);
    }
    assert!(rig.acts(NODE).is_empty());
    assert!(rig.retries().is_empty());
    assert_eq!(rig.acts(RUST), POINTS.map(|point| (slot(point, ""), Action::of(&"basic"))));
    let layout = rig.draw(cx);
    assert_eq!(layout.saved, saved());
    assert_eq!(ids_in_more(&layout.items, &layout.offered), [MULTI]);
    for point in POINTS {
        rig.press(cx, point, MULTI);
    }
    assert_eq!(rig.acts(NODE), [(slot(Point::Line, "second"), Action::of(&"same"))]);
    rig.finish(cx);
}

#[gpui::test]
fn a_conflict_at_one_point_leaves_the_other_point_with_the_same_key_alone(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let trail = slot(Point::Collapsed, "left");
    let line = slot(Point::Line, "right");
    rig.change(NODE, &trail, view(Point::Collapsed, "left", "trail"));
    rig.change(NODE, &line, view(Point::Line, "right", "line"));
    rig.change(NODE, &slot(Point::Collapsed, "other"), view(Point::Collapsed, "left", "wrong"));
    assert!(rig.draw(cx).offered.is_empty());
    for point in POINTS {
        rig.press(cx, point, MULTI);
    }
    rig.change(NODE, &slot(Point::Collapsed, "other"), Value::Null);
    rig.change(NODE, &slot(Point::Line, "other"), view(Point::Line, "  ", "wrong"));
    let layout = rig.draw(cx);
    assert_eq!(ids_in_more(&layout.items, &layout.offered), [MULTI]);
    for point in POINTS {
        rig.press(cx, point, MULTI);
    }
    assert_eq!(rig.acts(NODE), [(line, Action::of(&"line")), (trail, Action::of(&"trail"))]);
    rig.finish(cx);
}

#[gpui::test]
fn stale_clicks_stay_rejected_until_a_unique_refresh_but_text_can_change(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let mut expected = Vec::new();
    for point in POINTS {
        let a = slot(point, "a");
        let b = slot(point, "b");
        let original = view(point, "first", "go");
        rig.change(NODE, &a, original.clone());
        rig.draw(cx);
        let mut updated = view(point, "second", "go");
        if point == Point::Collapsed {
            updated["progress"] = json!(fuyu_view::Amount::Value(0.5));
        }
        rig.change(NODE, &a, updated);
        rig.press(cx, point, MULTI);
        expected.push((a.clone(), Action::of(&"go")));
        assert_eq!(rig.acts(NODE), expected);
        rig.change(NODE, &b, original);
        rig.press(cx, point, MULTI);
        rig.change(NODE, &b, Value::Null);
        rig.press(cx, point, MULTI);
        rig.draw(cx);
        rig.change(NODE, &a, view(point, "second", "changed"));
        rig.press(cx, point, MULTI);
        rig.draw(cx);
        rig.change(NODE, &a, Value::Null);
        rig.press(cx, point, MULTI);
        rig.change(NODE, &a, view(point, "second", "changed"));
        rig.press(cx, point, MULTI);
        rig.draw(cx);
        rig.change(NODE, &a, Value::Null);
        rig.change(NODE, &b, view(point, "second", "changed"));
        rig.press(cx, point, MULTI);
        assert_eq!(rig.acts(NODE), expected);
        rig.draw(cx);
        rig.press(cx, point, MULTI);
        expected.push((b, Action::of(&"changed")));
        assert_eq!(rig.acts(NODE), expected);
    }
    rig.finish(cx);
}

#[gpui::test]
fn an_observed_conflict_revokes_the_old_click_even_when_its_redraw_is_superseded(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    for point in POINTS {
        rig.change(NODE, &slot(point, "a"), view(point, "first", "go"));
    }
    rig.draw(cx);
    let held = rig.held(cx, MULTI);
    for point in POINTS {
        rig.change(NODE, &slot(point, "b"), view(point, "second", "go"));
    }
    rig.island.update(cx, |_, _, cx| {
        rig.bridge.read_all(Point::Collapsed, Bridge::trails, cx);
        rig.bridge.read_all(Point::Line, Bridge::lines, cx);
        for point in POINTS {
            rig.change(NODE, &slot(point, "b"), Value::Null);
        }
    }).unwrap();
    cx.run_until_parked();
    for point in POINTS {
        rig.press(cx, point, MULTI);
    }
    assert!(rig.acts(NODE).is_empty());
    rig.draw(cx);
    assert_ne!(rig.held(cx, MULTI).id(), held.id());
    assert_eq!(rig.release(cx, &held), TrailReply::Rejected);
    for point in POINTS {
        rig.press(cx, point, MULTI);
    }
    assert_eq!(rig.acts(NODE), POINTS.map(|point| (slot(point, "a"), Action::of(&"go"))));
    rig.finish(cx);
}

#[path = "refresh/frames.rs"]
mod frames;

#[path = "tests/continuity.rs"]
mod continuity;

#[path = "tests/body.rs"]
mod body;

#[path = "tests/waiting_rows.rs"]
mod waiting_rows;

#[gpui::test]
fn a_stable_trail_returns_while_the_other_plugin_outpaces_every_decode(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let point = Point::Collapsed;
    let a = slot(point, "one#two");
    let conflict = slot(point, "other");
    let clock = slot(point, "");
    let tick = |n: u32| {
        let mut next = view(point, &n.to_string(), "clock");
        next["progress"] = json!(fuyu_view::Amount::Value(f64::from(n) / 100.0));
        rig.change(RUST, &clock, next);
    };
    let refresh = |cx: &mut TestAppContext, n: u32| {
        rig.island.update(cx, |island, window, cx| {
            tick(n);
            let at = At { plugin: RUST.into(), surface: clock.clone() };
            rig.bridge.placed(&at, island, window, cx);
            tick(n + 1);
        }).unwrap();
        cx.run_until_parked();
    };
    rig.change(NODE, &a, view(point, "first", "go"));
    tick(0);
    rig.draw(cx);
    let old = rig.held(cx, MULTI);
    let other = rig.held(cx, BASIC);
    rig.change(NODE, &conflict, view(point, "second", "wrong"));
    refresh(cx, 1);
    assert!(rig.island.update(cx, |island, _, _| island.trail_target(MULTI)).unwrap().is_none());
    assert_eq!(rig.held(cx, BASIC), other);
    rig.change(NODE, &conflict, Value::Null);
    refresh(cx, 3);
    let current = rig.held(cx, MULTI);
    assert!(current.id().interactive());
    assert_eq!(current.page(), None);
    assert_ne!(current.id(), old.id());
    let entries = rig.island.update(cx, |island, _, _| island.bar_originals()).unwrap();
    let order: Vec<_> = entries.iter().map(|entry| (entry.id.as_str(), entry.rank)).collect();
    assert_eq!(order, [(BASIC, 0), (MULTI, 1)]);
    for n in (5..25).step_by(2) {
        refresh(cx, n);
        assert_eq!(rig.held(cx, MULTI), current);
        assert_eq!(rig.held(cx, BASIC), other);
    }
    assert_eq!(rig.release(cx, &old), TrailReply::Rejected);
    assert_eq!(rig.release(cx, &current), TrailReply::Accepted);
    assert_eq!(rig.release(cx, &other), TrailReply::Accepted);
    assert_eq!(rig.acts(NODE), [(a, Action::of(&"go"))]);
    assert_eq!(rig.acts(RUST), [(clock, Action::of(&"clock"))]);
    rig.finish(cx);
}

#[gpui::test]
fn a_trail_retry_and_its_replacement_stay_separate_during_unrelated_changes(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let point = Point::Collapsed;
    let a = slot(point, "one");
    let clock = slot(point, "");
    let refresh = |cx: &mut TestAppContext, content, tick: &str| {
        rig.change(NODE, &a, content);
        rig.island.update(cx, |_, _, cx| {
            rig.bridge.read_all(point, Bridge::trails, cx);
            rig.change(RUST, &clock, view(point, tick, "clock"));
        }).unwrap();
        cx.run_until_parked();
    };
    rig.change(RUST, &clock, view(point, "0", "clock"));
    rig.draw(cx);
    let held = rig.held(cx, BASIC);
    refresh(cx, json!(7), "1");
    let retry = rig.held(cx, MULTI);
    assert!(retry.id().interactive());
    assert_eq!(retry.page(), None);
    assert!(rig.retries().is_empty());
    assert_eq!(rig.release(cx, &retry), TrailReply::Accepted);
    assert_eq!(rig.retries(), [At { plugin: NODE.into(), surface: a.clone() }]);
    refresh(cx, view(point, "fixed", "retry-view"), "2");
    let current = rig.held(cx, MULTI);
    assert!(current.id().interactive());
    assert_ne!(current.id(), retry.id());
    assert_eq!(rig.release(cx, &retry), TrailReply::Rejected);
    assert_eq!(rig.release(cx, &current), TrailReply::Accepted);
    assert_eq!(rig.acts(NODE), [(a, Action::of(&"retry-view"))]);
    assert!(rig.retries().is_empty());
    assert_eq!(rig.held(cx, BASIC), held);
    rig.finish(cx);
}

#[gpui::test]
fn only_a_unique_failed_view_can_retry_and_it_never_sends_an_action(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    for point in POINTS {
        let broken = slot(point, "broken");
        let other = slot(point, "other");
        rig.change(NODE, &broken, json!(7));
        rig.draw(cx);
        if point == Point::Collapsed {
            let held = rig.held(cx, MULTI);
            assert_eq!(rig.release(cx, &held), TrailReply::Accepted);
        } else {
            rig.press(cx, point, MULTI);
        }
        assert_eq!(rig.retries(), [At { plugin: NODE.into(), surface: broken.clone() }]);
        rig.change(NODE, &other, view(point, "second", "retry-view"));
        rig.press(cx, point, MULTI);
        rig.draw(cx);
        rig.press(cx, point, MULTI);
        assert!(rig.retries().is_empty());
        rig.change(NODE, &other, Value::Null);
        rig.draw(cx);
        rig.change(NODE, &broken, view(point, "fixed", "retry-view"));
        rig.press(cx, point, MULTI);
        assert!(rig.retries().is_empty());
    }
    assert!(rig.acts(NODE).is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn a_stale_default_page_cannot_open_from_the_same_click(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let kernel = &rig.world.kernel;
    let pages = kernel.plugins().iter().flat_map(|plugin| rig.bridge.entries(kernel, plugin)).collect();
    rig.island.update(cx, |island, _, cx| island.set_pages(pages, cx)).unwrap();
    for point in POINTS {
        let a = slot(point, "a");
        let b = slot(point, "b");
        rig.change(NODE, &a, view(point, "first", ""));
        rig.draw(cx);
        rig.change(NODE, &b, view(point, "second", "go"));
        let clicked = |cx: &mut TestAppContext| {
            rig.island.update(cx, |island, window, cx| {
                match point {
                    Point::Collapsed => {
                        let target = island.trail_target(MULTI).unwrap();
                        match rig.bridge.try_trail(&target, cx) {
                            TrailReply::Rejected => return false,
                            TrailReply::Open(page) => assert_eq!(page.as_ref(), PAGE),
                            TrailReply::Accepted => panic!(),
                        }
                    }
                    Point::Line => rig.bridge.line_pressed(&MULTI.into(), cx),
                    _ => unreachable!(),
                }
                island.open_at(Some(PAGE), OpenedBy::Click, window, cx);
                let open = island.is_open();
                if open {
                    assert_eq!(island.active_page().unwrap().as_ref(), PAGE);
                    island.fold(window, cx);
                }
                open
            }).unwrap()
        };
        assert!(!clicked(cx));
        rig.press(cx, point, MULTI);
        assert!(!cx.update(|cx| rig.bridge.opens_beside(PAGE, true, cx)));
        rig.change(NODE, &b, Value::Null);
        assert!(!clicked(cx));
        rig.draw(cx);
        assert!(clicked(cx));
    }
    assert!(rig.acts(NODE).is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn line_visibility_and_expiry_follow_the_complete_surface_even_when_the_key_stays(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let a = slot(Point::Line, "a");
    let b = slot(Point::Line, "b");
    let key = SharedString::from(MULTI);
    let revision = || rig.world.kernel.placed(Point::Line)[0].revision;
    rig.change(NODE, &a, view(Point::Line, "one", "go"));
    rig.paint_line(cx);
    let before = revision();
    rig.change(NODE, &b, view(Point::Line, "two", "go"));
    cx.update(|cx| rig.bridge.line_over(&key, before, cx));
    rig.change(NODE, &a, Value::Null);
    rig.paint_line(cx);
    cx.update(|cx| {
        rig.bridge.line_over(&key, before, cx);
        rig.bridge.line_over(&key, revision(), cx);
        rig.bridge.line_seen(None, cx);
    });
    let heard = rig.heard(NODE);
    let seen: Vec<_> = heard.iter().filter_map(|message| match message {
        Inbound::Visible { surface, visible } => Some((surface, *visible)),
        _ => None,
    }).collect();
    assert_eq!(seen, [(&a, true), (&a, false), (&b, true), (&b, false)]);
    let closed: Vec<_> = heard.iter().filter_map(|message| match message {
        Inbound::Closed { surface, why } => Some((surface, why)),
        _ => None,
    }).collect();
    assert_eq!(closed, [(&b, &Closed::Expired)]);
    rig.finish(cx);
}

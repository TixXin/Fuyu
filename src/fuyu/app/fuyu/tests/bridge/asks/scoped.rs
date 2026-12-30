use std::sync::atomic::Ordering;

use app_kernel::{Patience, Why};
use fuyu_api::{Inbound, PluginRuntime, Point, Surface};
use gpui::TestAppContext;

use super::{Rig, point};
use crate::fake;
use Event::{Hidden, Pressed, Shown};

const A: &str = "@a/agents";
const B: &str = "@b/agents";
const OWNER: &str = "@c/sync";
const MAIN: &str = "@a/agents#main";
const BUTTON: &str = "drawn:sync:34";

fn pages() -> [String; 2] {
    [point("island.page/v2", "main", ""), point("island.page/v2", "detail", "")]
}

fn install(rig: &Rig, plugin: &str, runtime: PluginRuntime, points: &[String]) {
    let mut manifest = format!("points = [{}]", points.join(", "));
    if runtime == PluginRuntime::Node {
        rig.world.fakes.node.store(true, Ordering::SeqCst);
        manifest.push_str("\nruntime = \"node\"");
    }
    let folder = rig.world.package(plugin, "1.0.0", "drawing", &manifest);
    if runtime == PluginRuntime::Node {
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    rig.runtime.block_on(rig.world.kernel.install(folder, false, Patience::User)).unwrap();
    rig.runtime.block_on(rig.world.up(plugin));
}

fn button(rig: &Rig, runtime: PluginRuntime, names: &[&str]) {
    let header = point("island.header/v2", "sync", &format!(", pages = {names:?}"));
    install(rig, OWNER, runtime, &[header, point("island.page/v2", "own", "")]);
}

fn setup(cx: &mut TestAppContext, runtime: PluginRuntime, names: &[&str]) -> Rig {
    let rig = Rig::new(cx, &[]);
    install(&rig, A, PluginRuntime::Rust, &pages());
    install(&rig, B, PluginRuntime::Node, &pages());
    button(&rig, runtime, names);
    rig.ready(cx);
    rig
}

#[derive(Debug, PartialEq)]
enum Event {
    Shown,
    Hidden,
    Pressed,
}

fn events(world: &fake::World) -> Vec<Event> {
    let mut events = Vec::new();
    for (plugin, text) in fake::lock(&world.fakes.heard).iter() {
        let (surface, event) = match serde_json::from_str::<Inbound>(text).unwrap() {
            Inbound::Visible { surface, visible } if surface.point == Point::Header => {
                (surface, if visible { Shown } else { Hidden })
            }
            Inbound::Act { surface, act, .. } => {
                assert_eq!(act.action.read::<String>().unwrap(), "Pressed");
                (surface, Pressed)
            }
            _ => continue,
        };
        assert_eq!(plugin.as_ref(), OWNER);
        assert_eq!(surface, Surface::new(Point::Header, "sync"));
        events.push(event);
    }
    events
}

fn expect(rig: &mut Rig, cx: &mut TestAppContext, expected: &[Event]) {
    rig.see(cx, "header notifications", |_, world| events(world).len() >= expected.len());
    assert_eq!(events(&rig.world), expected);
}

fn visit(rig: &mut Rig, cx: &mut TestAppContext, key: &str, visible: bool) {
    rig.open(cx, key);
    let label = format!("drawn:{}:", key.split_once('#').unwrap().1);
    rig.see(cx, key, |frame, _| frame.contains(&label) && frame.contains(BUTTON) == visible);
    let active = rig.island.read_with(cx, |island, _| island.active_page().cloned()).unwrap();
    assert_eq!(active.as_deref(), Some(key));
}

#[gpui::test]
fn only_the_named_page_shows_the_other_plugins_button_and_the_owner_gets_the_press(cx: &mut TestAppContext) {
    for runtime in [PluginRuntime::Rust, PluginRuntime::Node] {
        let mut rig = setup(cx, runtime, &[MAIN]);
        visit(&mut rig, cx, "@b/agents#main", false);
        visit(&mut rig, cx, "@a/agents#detail", false);
        visit(&mut rig, cx, MAIN, true);
        rig.press(cx, BUTTON);
        expect(&mut rig, cx, &[Shown, Pressed]);
        visit(&mut rig, cx, "@b/agents#main", false);
        visit(&mut rig, cx, "@b/agents#detail", false);
        visit(&mut rig, cx, MAIN, true);
        rig.fold(cx);
        expect(&mut rig, cx, &[Shown, Pressed, Hidden, Shown, Hidden]);
        rig.close(cx);
    }
}

#[gpui::test]
fn a_short_name_still_covers_both_authors_and_a_full_name_only_covers_one(cx: &mut TestAppContext) {
    for (names, other, own) in [(&["agents"][..], true, false), (&[A][..], false, false), (&[][..], true, true)] {
        let mut rig = setup(cx, PluginRuntime::Rust, names);
        visit(&mut rig, cx, MAIN, true);
        visit(&mut rig, cx, "@a/agents#detail", true);
        visit(&mut rig, cx, "@b/agents#main", other);
        visit(&mut rig, cx, "@b/agents#detail", other);
        visit(&mut rig, cx, "@c/sync#own", own);
        rig.fold(cx);
        expect(&mut rig, cx, &[Shown, Hidden]);
        rig.close(cx);
    }
}

#[gpui::test]
fn mixed_references_share_one_visibility_interval_across_matching_pages(cx: &mut TestAppContext) {
    let names = ["@missing/agents", MAIN, B, "@b/agents#main", MAIN, "@a/agents#missing"];
    let mut rig = setup(cx, PluginRuntime::Node, &names);
    visit(&mut rig, cx, "@a/agents#detail", false);
    visit(&mut rig, cx, MAIN, true);
    visit(&mut rig, cx, "@b/agents#main", true);
    visit(&mut rig, cx, "@b/agents#detail", true);
    visit(&mut rig, cx, "@c/sync#own", false);
    expect(&mut rig, cx, &[Shown, Hidden]);
    rig.close(cx);
}

#[gpui::test]
fn removing_restoring_and_disabling_the_target_never_moves_the_button_to_the_other_author(cx: &mut TestAppContext) {
    let mut rig = setup(cx, PluginRuntime::Node, &[MAIN]);
    visit(&mut rig, cx, MAIN, true);
    expect(&mut rig, cx, &[Shown]);

    let without_main = [
        point("island.page/v2", "detail", ""),
        point("plugin-window/v1", "main", r#", window = "popup""#),
        point("settings.page/v2", "main", ""),
    ];
    install(&rig, A, PluginRuntime::Rust, &without_main);
    rig.frame(cx);
    visit(&mut rig, cx, "@a/agents#detail", false);
    visit(&mut rig, cx, "@b/agents#main", false);
    expect(&mut rig, cx, &[Shown, Hidden]);

    install(&rig, A, PluginRuntime::Rust, &pages());
    rig.frame(cx);
    visit(&mut rig, cx, MAIN, true);
    expect(&mut rig, cx, &[Shown, Hidden, Shown]);
    rig.runtime.block_on(rig.world.kernel.turn_off(A, Why::User)).unwrap();
    rig.frame(cx);
    visit(&mut rig, cx, "@b/agents#main", false);
    expect(&mut rig, cx, &[Shown, Hidden, Shown, Hidden]);

    rig.runtime.block_on(rig.world.kernel.turn_on(A)).unwrap();
    rig.runtime.block_on(rig.world.up(A));
    rig.frame(cx);
    visit(&mut rig, cx, MAIN, true);
    rig.fold(cx);
    expect(&mut rig, cx, &[Shown, Hidden, Shown, Hidden, Shown, Hidden]);
    rig.close(cx);
}

#[gpui::test]
fn a_same_version_reinstall_reads_the_button_owners_new_targets(cx: &mut TestAppContext) {
    let mut rig = setup(cx, PluginRuntime::Rust, &[MAIN]);
    visit(&mut rig, cx, MAIN, true);
    visit(&mut rig, cx, "@b/agents#detail", false);
    expect(&mut rig, cx, &[Shown, Hidden]);
    button(&rig, PluginRuntime::Rust, &["@b/agents#detail"]);
    rig.see(cx, "the new target is already active", |frame, _| frame.contains(BUTTON));
    visit(&mut rig, cx, MAIN, false);
    expect(&mut rig, cx, &[Shown, Hidden, Shown, Hidden]);
    rig.close(cx);
}

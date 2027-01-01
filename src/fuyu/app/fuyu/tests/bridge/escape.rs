use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use app_kernel::{News, Why};
use app_shell_ui::Host;
use fuyu_api::{Frame, Inbound, Outbound, Surface};
use fuyu_view::{Node, column, text};
use gpui::{SharedString, TestAppContext};
use serde_json::json;

use crate::{
    asks::{Rig, point},
    fake,
};

const CLEARED: &str = "Clear";

static DRAWS_SLOWLY: AtomicBool = AtomicBool::new(false);

fn answering() -> fake::Act {
    let mut answer = true;
    Box::new(move |message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({ "serves": [] })),
            Inbound::Stop { id } => out.done(*id, json!(null)),
            Inbound::Act { surface, act, .. } if act.action.0.contains(CLEARED) => {
                answer = false;
                if surface.id == "main" {
                    out.said.push(Outbound::Changed { surface: surface.clone(), list: None });
                }
            }
            Inbound::Render { id, surface, .. } => {
                while surface.id == "late" && DRAWS_SLOWLY.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(1));
                }
                let shown = answer && surface.id != "plain";
                let words = if shown { "with an answer" } else { "nothing left" };
                let page = column([text(format!("{} {words}", surface.id))]);
                let tree: Node = if shown { page.on_escape(CLEARED).into() } else { page.into() };
                out.done(*id, serde_json::to_value(tree).expect("a tree"));
            }
            _ => {}
        }
        Ok(())
    })
}

fn opened(cx: &mut TestAppContext, page: &str) -> Rig {
    let mut rig = Rig::with(cx, answering, &[("@a/one", &[point("island.page/v2", page, "")])], |_| {});
    rig.ready(cx);
    rig.open(cx, &format!("@a/one#{page}"));
    rig.see(cx, "the page", |frame, _| frame.contains(&format!("{page} ")));
    rig
}

fn escape(rig: &mut Rig, cx: &mut TestAppContext) {
    rig.window.simulate_keystrokes("escape");
    cx.run_until_parked();
}

#[gpui::test]
fn escape_clears_the_page_once_and_folds_the_island_after_that(cx: &mut TestAppContext) {
    let mut rig = opened(cx, "main");
    escape(&mut rig, cx);
    assert!(rig.is_open(cx));
    rig.see(cx, "the answer leaving", |frame, _| frame.contains("nothing left"));
    assert_eq!(rig.world.heard("@a/one", CLEARED), 1);
    escape(&mut rig, cx);
    assert!(!rig.is_open(cx));
    assert_eq!(rig.world.heard("@a/one", CLEARED), 1);
    rig.close(cx);
}

#[gpui::test]
fn a_plugin_that_draws_nothing_new_cannot_keep_the_island_open(cx: &mut TestAppContext) {
    let mut rig = opened(cx, "stuck");
    escape(&mut rig, cx);
    assert!(rig.is_open(cx));
    rig.see(cx, "the plugin hearing of it", |_, world| world.heard("@a/one", CLEARED) == 1);
    escape(&mut rig, cx);
    assert!(!rig.is_open(cx));
    assert_eq!(rig.world.heard("@a/one", CLEARED), 1);
    rig.close(cx);
}

#[gpui::test]
fn a_page_asked_for_before_the_press_does_not_take_the_next_one(cx: &mut TestAppContext) {
    let mut rig = opened(cx, "late");
    DRAWS_SLOWLY.store(true, Ordering::Release);
    rig.told(cx, News::Changed { plugin: "@a/one".into(), surface: Surface::page("late"), list: None });
    escape(&mut rig, cx);
    assert!(rig.is_open(cx));
    DRAWS_SLOWLY.store(false, Ordering::Release);
    let asked_after_it = rig.world.kernel.render("@a/one", Surface::page("late"), Frame::new(640, 360, true));
    rig.runtime.block_on(asked_after_it).expect("a page");
    rig.frame(cx);
    escape(&mut rig, cx);
    assert!(!rig.is_open(cx));
    rig.close(cx);
}

#[gpui::test]
fn a_page_without_it_folds_at_the_first_press(cx: &mut TestAppContext) {
    let mut rig = opened(cx, "plain");
    escape(&mut rig, cx);
    assert!(!rig.is_open(cx));
    assert_eq!(rig.world.heard("@a/one", CLEARED), 0);
    rig.close(cx);
}

fn still_wants_it(rig: &Rig, cx: &mut TestAppContext) -> bool {
    cx.run_until_parked();
    cx.update(|cx| rig.bridge.escape(&SharedString::from("@a/one#stuck"), cx))
}

#[gpui::test]
fn a_page_that_is_folded_away_wants_nothing_any_more(cx: &mut TestAppContext) {
    let rig = opened(cx, "stuck");
    rig.fold(cx);
    assert!(!still_wants_it(&rig, cx));
    rig.close(cx);
}

#[gpui::test]
fn a_delayed_press_cannot_take_a_second_visit_to_the_same_page(cx: &mut TestAppContext) {
    let mut rig = opened(cx, "stuck");
    let key = "@a/one#stuck";
    let old = rig.bridge.capture_page_escape(key).unwrap();
    rig.fold(cx);
    cx.run_until_parked();
    assert!(rig.bridge.capture_page_escape(key).is_none());
    rig.open(cx, key);
    rig.see_in(cx, "重开后重新画出返回动作", |_, rig| rig.bridge.capture_page_escape(key).is_some());
    assert!(!old());
    let duplicate = rig.bridge.capture_page_escape(key).unwrap();
    escape(&mut rig, cx);
    assert!(rig.is_open(cx));
    assert!(!duplicate());
    rig.see(cx, "只收到这次按键", |_, world| world.heard("@a/one", CLEARED) == 1);
    escape(&mut rig, cx);
    assert!(!rig.is_open(cx));
    assert_eq!(rig.world.heard("@a/one", CLEARED), 1);
    rig.close(cx);
}

#[gpui::test]
fn a_plugin_that_is_off_wants_nothing_any_more(cx: &mut TestAppContext) {
    let rig = opened(cx, "stuck");
    rig.runtime.block_on(rig.world.kernel.turn_off("@a/one", Why::User)).expect("it is off");
    assert!(!still_wants_it(&rig, cx));
    rig.close(cx);
}

#[gpui::test]
fn a_pop_up_asks_its_plugin_before_it_closes(cx: &mut TestAppContext) {
    let popup = point("plugin-window/v1", "stuck", r#", window = "popup""#);
    let mut rig = Rig::with(cx, answering, &[("@a/one", &[popup])], |_| {});
    rig.ready(cx);
    let before = cx.windows();
    cx.update(|cx| rig.bridge.press_popup("@a/one", "stuck", cx));
    let there = |cx: &TestAppContext| cx.windows().into_iter().find(|window| !before.contains(window));
    rig.see(cx, "the pop-up being asked for", |_, world| world.heard("@a/one", r#""render""#) > 0);
    let own = there(cx).expect("the window of the pop-up");
    let mut inside = gpui::VisualTestContext::from_window(own, cx);
    inside.simulate_accessibility_activation();
    let began = Instant::now();
    loop {
        rig.frame(cx);
        inside.update(|window, _| window.refresh());
        inside.run_until_parked();
        let drawn = inside.update(|window, _| window.last_a11y_tree_update().map(|tree| format!("{:?}", tree.nodes)));
        if drawn.is_some_and(|drawn| drawn.contains("stuck with an answer")) {
            break;
        }
        assert!(began.elapsed() < Duration::from_secs(20), "the pop-up was never drawn");
        std::thread::sleep(Duration::from_millis(1));
    }
    inside.simulate_keystrokes("escape");
    rig.see(cx, "the plugin hearing of it", |_, world| world.heard("@a/one", CLEARED) == 1);
    assert!(there(cx).is_some());
    rig.close(cx);
}

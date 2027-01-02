use app_shell_core::open::session::OpenedBy;
use gpui::{KeyUpEvent, Keystroke, Role, TestAppContext, px};

use super::{Bench, bench, page};

const PRESSABLE: [Role; 3] = [Role::Button, Role::Tab, Role::MenuItem];

fn opened<'a>(titles: &[(&'static str, &'static str)], cx: &'a mut TestAppContext) -> Bench<'a> {
    let mut bench = bench(cx);
    let pages = titles.iter().map(|(key, title)| {
        let mut page = page(key);
        page.title = (*title).into();
        page
    });
    let pages = pages.collect();
    bench.ask(|island, window, cx| {
        island.set_pages(pages, cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    bench.wait(1_000);
    bench
}

fn enter(bench: &mut Bench<'_>) {
    bench.keys("enter");
    let keystroke = Keystroke::parse("enter").unwrap();
    bench.cx.simulate_event(KeyUpEvent { keystroke });
}

#[gpui::test]
fn everything_that_can_be_pressed_has_a_name(cx: &mut TestAppContext) {
    let mut bench = opened(&[("a", "one"), ("b", "two"), ("c", "three")], cx);
    let nodes = bench.nodes();
    let pressable = nodes
        .iter()
        .filter(|node| PRESSABLE.contains(&node.role()))
        .collect::<Vec<_>>();
    assert!(pressable.len() >= 5);
    let silent = pressable
        .iter()
        .filter(|node| node.label().is_none_or(|label| label.trim().is_empty()))
        .collect::<Vec<_>>();
    assert!(silent.is_empty(), "{silent:?}");
}

fn focused(bench: &mut Bench<'_>) -> Option<String> {
    bench.redraw();
    bench.cx.update(|window, _| {
        let tree = window.last_a11y_tree_update()?;
        let (_, node) = tree.nodes.iter().find(|(id, _)| *id == tree.focus)?;
        node.label().map(str::to_owned)
    })
}

#[gpui::test]
fn the_tab_key_goes_round_everything_and_enter_turns_the_page(cx: &mut TestAppContext) {
    let mut bench = opened(&[("a", "one"), ("b", "two")], cx);
    let mut walked: Vec<Option<String>> = Vec::new();
    loop {
        bench.keys("tab");
        let here = focused(&mut bench);
        if walked.contains(&here) || walked.len() > 30 {
            break;
        }
        walked.push(here);
    }
    let walked = walked.into_iter().flatten().collect::<Vec<_>>();
    for name in ["one", "two", "设置", "下一页：two"] {
        assert!(
            walked.iter().any(|known| known == name),
            "{name}: {walked:?}"
        );
    }
    assert!(walked.len() < 12, "{walked:?}");
    while focused(&mut bench).as_deref() != Some("下一页：two") {
        bench.keys("tab");
    }
    assert_eq!(bench.active().as_deref(), Some("a"));
    enter(&mut bench);
    assert_eq!(bench.active().as_deref(), Some("b"));
}

#[gpui::test]
fn page_down_and_page_up_scroll_a_long_page(cx: &mut TestAppContext) {
    let mut bench = opened(&[("a", "tall")], cx);
    let top = |bench: &mut Bench<'_>, key: &str| {
        bench.keys(key);
        bench.ask(|island, _, _| island.scroll.offset().y)
    };
    assert_eq!(top(&mut bench, "pageup"), px(0.0));
    let once = top(&mut bench, "pagedown");
    assert!(once < px(-100.0), "{once:?}");
    let twice = top(&mut bench, "pagedown");
    assert!(twice < once);
    for _ in 0..20 {
        top(&mut bench, "pagedown");
    }
    let end = bench.ask(|island, _, _| island.scroll.offset().y);
    let most = bench.ask(|island, _, _| island.scroll.max_offset().y);
    assert_eq!(end, -most);
    assert!(top(&mut bench, "pageup") > end);
}

#[gpui::test]
fn space_and_enter_on_hover_arrows_and_tabs_activate_once(cx: &mut TestAppContext) {
    let mut bench = opened(&[("a", "one"), ("b", "two"), ("c", "three")], cx);
    let mut step = 0;
    while focused(&mut bench).as_deref() != Some("下一页：two") && step < 30 {
        bench.keys("tab");
        step += 1;
    }
    assert_eq!(focused(&mut bench).as_deref(), Some("下一页：two"));
    assert_eq!(bench.active().as_deref(), Some("a"));
    bench.press_key("space");
    assert_eq!(bench.active().as_deref(), Some("b"));
    bench.press_key("enter");
    assert_eq!(bench.active().as_deref(), Some("c"));
    let mut step = 0;
    while focused(&mut bench).as_deref() != Some("one") && step < 30 {
        bench.keys("tab");
        step += 1;
    }
    assert_eq!(focused(&mut bench).as_deref(), Some("one"));
    bench.press_key("space");
    assert_eq!(bench.active().as_deref(), Some("a"));
}

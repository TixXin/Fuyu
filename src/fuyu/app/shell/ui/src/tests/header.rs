use app_shell_core::open::session::OpenedBy;
use gpui::{KeyUpEvent, Keystroke, Role, TestAppContext, accesskit::Live};

use super::{Bench, bench, notice, page};

const NAMES: [&str; 26] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s",
    "t", "u", "v", "w", "x", "y", "z",
];

fn opened(count: usize, cx: &mut TestAppContext) -> Bench<'_> {
    let mut bench = bench(cx);
    let pages = NAMES[..count].iter().map(|name| page(name)).collect();
    bench.ask(|island, window, cx| {
        island.set_pages(pages, cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    bench.wait(1_000);
    bench
}

fn tabs(bench: &mut Bench<'_>) -> Vec<String> {
    let nodes = bench.nodes().into_iter();
    nodes
        .filter(|node| node.role() == Role::Tab)
        .filter_map(|node| node.label().map(str::to_owned))
        .collect()
}

#[gpui::test]
fn pages_without_room_wait_in_a_menu_and_can_be_opened(cx: &mut TestAppContext) {
    let mut bench = opened(26, cx);
    let shown = tabs(&mut bench);
    assert!(shown.len() > 5 && shown.len() < 26, "{shown:?}");
    assert_eq!(shown.first().map(String::as_str), Some("page a"));
    assert!(!shown.contains(&"page z".to_owned()));
    bench.press("更多页面");
    bench.wait(1_000);
    bench.press("page z");
    assert_eq!(bench.active().as_deref(), Some("z"));
}

#[gpui::test]
fn a_few_pages_need_no_menu(cx: &mut TestAppContext) {
    let mut bench = opened(6, cx);
    assert_eq!(tabs(&mut bench).len(), 6);
    assert!(!bench.shows("更多页面"));
}

#[gpui::test]
fn the_tab_key_walks_the_pages_and_enter_opens_one(cx: &mut TestAppContext) {
    let mut bench = opened(3, cx);
    bench.keys("tab");
    bench.keys("tab");
    assert_eq!(bench.active().as_deref(), Some("a"));
    bench.keys("enter");
    let keystroke = Keystroke::parse("enter").unwrap();
    bench.cx.simulate_event(KeyUpEvent { keystroke });
    assert_eq!(bench.active().as_deref(), Some("b"));
}

#[gpui::test]
fn a_banner_is_read_aloud_when_it_comes(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.notify_user(notice("a", "1"), window, cx);
    });
    bench.wait(1_000);
    let nodes = bench.nodes();
    let banner = nodes.iter().find(|node| node.live().is_some());
    assert_eq!(banner.and_then(|node| node.live()), Some(Live::Polite));
}

#[gpui::test]
fn the_pill_lies_under_its_page_however_the_screen_is_scaled(cx: &mut TestAppContext) {
    let mut bench = opened(9, cx);
    for scale in [1.0, 1.1, 1.25, 1.75] {
        bench.cx.simulate_scale_factor_change(scale);
        for name in [NAMES[0], NAMES[4], NAMES[8]] {
            bench.ask(|island, window, cx| island.go(name, window, cx));
            bench.wait(1_500);
            let tab = bench.sides(&format!("page {name}")).unwrap();
            let pill = bench.cx.debug_bounds("pill").unwrap();
            let off = f64::from(f32::from(pill.center().x)) - (tab.0 + tab.2) / 2.0;
            assert!(off.abs() <= 1.0, "{off} beside {name} at {scale}");
        }
    }
}

use app_shell_core::open::session::OpenedBy;
use gpui::{KeyUpEvent, Keystroke, Role, TestAppContext, accesskit::Live, point, px};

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
fn the_name_of_a_page_stays_inside_the_island_and_clear_of_the_pointer(cx: &mut TestAppContext) {
    let mut bench = opened(3, cx);
    for name in ["page a", "page c"] {
        let (left, top, right, bottom) = bench.sides(name).unwrap();
        let at = point(px(((left + right) / 2.0) as f32), px(((top + bottom) / 2.0) as f32));
        bench.move_to(at);
        bench.wait(700);
        let tip = bench.cx.debug_bounds("tip").expect("resting on a page says its name");
        assert!(tip.top() - at.y >= px(20.0), "{name}: {tip:?}");
        let inside = bench.ask(|island, _, _| [tip.left(), tip.right()].map(|x| island.covers((f32::from(x), f32::from(tip.bottom())))));
        assert_eq!(inside, [true, true], "{name}: {tip:?}");
        bench.move_to(point(at.x, at.y + px(200.0)));
        bench.wait(100);
    }
}

#[gpui::test]
fn duplicate_names_follow_the_users_order_across_the_more_button(cx: &mut TestAppContext) {
    let mut settings = crate::tests::plain();
    settings.panel.width = 480.0;
    settings.layout.order = NAMES.iter().rev().map(|key| key.to_string()).collect();
    for key in ["a", "m", "n", "y", "z"] {
        settings.layout.set_name(key, Some("录音库"));
    }
    settings.layout.set_hidden("m", true);
    let mut bench = super::bench_with(cx, settings.clone());
    bench.ask(|island, window, cx| {
        island.set_pages(NAMES.into_iter().map(page).collect(), cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    bench.wait(1_000);
    let shown = tabs(&mut bench);
    assert_eq!(&shown[..3], ["录音库 · 同名页 1/4", "录音库 · 同名页 2/4", "page x"]);
    bench.press("录音库 · 同名页 2/4");
    assert_eq!(bench.active().as_deref(), Some("y"));
    bench.press("更多页面");
    bench.wait(1_000);
    bench.keys("end");
    assert!(bench.nodes().iter().any(|node| {
        node.role() == Role::MenuItemRadio && node.label() == Some("录音库")
            && node.description() == Some("同名页 4/4")
    }));
    assert_eq!(bench.active().as_deref(), Some("y"));
    bench.press_key("enter");
    bench.wait(1_000);
    assert_eq!(bench.active().as_deref(), Some("a"));
    assert!(bench.shows("更多页面：录音库 · 同名页 4/4"));
    let focus = bench.cx.update(|window, cx| window.focused(cx));
    bench.press_key("enter");
    bench.wait(1_000);
    assert!(bench.shows("更多页面"));
    bench.keys("escape");
    assert_eq!(bench.face(), crate::Face::Panel);
    assert_eq!(bench.active().as_deref(), Some("a"));
    assert_eq!(bench.cx.update(|window, cx| window.focused(cx)), focus);
    bench.ask(|island, window, cx| island.go("n", window, cx));
    assert!(bench.shows("更多页面：录音库 · 同名页 3/4"));
    settings.panel.width = 900.0;
    bench.ask(|island, _, cx| island.set_settings(settings, cx));
    bench.wait(1_000);
    assert!(tabs(&mut bench).contains(&"录音库 · 同名页 3/4".to_owned()));
    assert_eq!(bench.active().as_deref(), Some("n"));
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

#[gpui::test]
fn a_changed_title_hover_and_wheel_follow_the_visible_tabs(cx: &mut TestAppContext) {
    use app_shell_core::settings::IslandSettings;
    use gpui::{point, px};

    let mut bench = opened(4, cx);
    let mut chosen = IslandSettings { hover_switch: true, wheel_switch: true, ..crate::tests::plain() };
    chosen.layout.set_name("c", Some("Third"));
    chosen.layout.set_hidden("b", true);
    bench.ask(|island, _, cx| island.set_settings(chosen, cx));
    bench.redraw();
    assert_eq!(tabs(&mut bench), ["page a", "Third", "page d"]);
    let (left, top, right, bottom) = bench.sides("Third").unwrap();
    let at = point(px(((left + right) / 2.0) as f32), px(((top + bottom) / 2.0) as f32));
    bench.move_to(at);
    bench.wait(100);
    assert_eq!(bench.active().as_deref(), Some("a"));
    bench.wait(25);
    assert_eq!(bench.active().as_deref(), Some("c"));
    bench.wheel(at, 100.0);
    assert_eq!(bench.active().as_deref(), Some("a"));
}

#[gpui::test]
fn blank_header_and_escape_each_close_just_one_layer(cx: &mut TestAppContext) {
    let mut bench = opened(26, cx);
    bench.host.takes_escape.set(true);
    bench.press("更多页面");
    bench.keys("escape");
    assert!(bench.host.escapes.take().is_empty());
    assert_eq!(bench.face(), crate::Face::Panel);
    bench.ask(|island, _, cx| island.set_pages(vec![page("a")], cx));
    let blank = gpui::point(gpui::px(500.0), gpui::px(25.0));
    bench.click(blank);
    assert_eq!(bench.host.escapes.take(), ["a"]);
    assert_eq!(bench.face(), crate::Face::Panel);
    bench.host.takes_escape.set(false);
    bench.click(blank);
    assert_eq!(bench.face(), crate::Face::Bar);
}

#[gpui::test]
fn extra_header_actions_are_visible_to_plugins_only_while_the_popover_is_open(cx: &mut TestAppContext) {
    let mut bench = opened(2, cx);
    let entries = ["one", "two", "three", "four", "five"].map(|key| crate::HeaderEntry {
        key: key.into(), plugin: key.into(), pages: Vec::new(),
    });
    bench.ask(|island, _, cx| island.set_headers(entries.to_vec(), cx));
    assert!(bench.shows("更多操作"));
    assert!(!bench.shows("header five"));
    bench.press("更多操作");
    bench.redraw();
    assert!(bench.shows("header five"));
    bench.keys("escape");
    assert_eq!(bench.face(), crate::Face::Panel);
    let counts: Vec<_> = bench.host.headers.take().iter().map(Vec::len).collect();
    assert_eq!(counts, [4, 5, 4]);
}

#[gpui::test]
fn a_page_puts_a_line_beside_the_settings_button_and_clear_of_the_handle(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.set_pages(vec![page("foot"), page("plain")], cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    bench.wait(1_000);
    let (left, top, _, bottom) = bench.sides("foot of the page").unwrap();
    let gear = bench.sides("设置").unwrap();
    assert!(((top + bottom) - (gear.1 + gear.3)).abs() < 2.0, "{top} {bottom} {gear:?}");
    assert!(left < 500.0);
    let in_the_middle = bench.ask(|island, _, _| island.covers((500.0, top as f32)));
    assert!(in_the_middle);
    bench.press("page plain");
    bench.wait(1_000);
    assert!(bench.sides("foot of the page").is_none());
}

#[gpui::test]
fn open_header_popover_and_size_menu_block_swipe_turn_and_collapse_keys(cx: &mut TestAppContext) {
    let mut bench = opened(3, cx);
    let (left, top, right, bottom) = bench.sides("浮屿").expect("island");
    let center = point(
        px(((left + right) / 2.0) as f32),
        px(((top + bottom) / 2.0) as f32),
    );
    let swipe = |bench: &mut Bench<'_>| {
        for (phase, dx) in [
            (gpui::TouchPhase::Started, 0.0),
            (gpui::TouchPhase::Started, -25.0),
            (gpui::TouchPhase::Moved, -40.0),
            (gpui::TouchPhase::Moved, -40.0),
            (gpui::TouchPhase::Ended, 0.0),
        ] {
            bench.cx.simulate_event(gpui::ScrollEvent {
                position: center,
                delta: gpui::ScrollDelta::Pixels(point(px(dx), px(0.0))),
                touch_phase: phase,
                ..gpui::ScrollEvent::default()
            });
            bench.wait(16);
        }
    };

    let entries = ["one", "two", "three", "four", "five"].map(|key| crate::HeaderEntry {
        key: key.into(),
        plugin: key.into(),
        pages: Vec::new(),
    });
    bench.ask(|island, _, cx| island.set_headers(entries.to_vec(), cx));
    bench.press("更多操作");
    bench.redraw();
    assert!(bench.shows("header five"));

    swipe(&mut bench);
    assert_eq!(bench.active().as_deref(), Some("a"));
    assert!(bench.shows("header five"));
    for key in ["right", "left", "alt-2", "ctrl-tab", "up"] {
        bench.keys(key);
        assert_eq!(bench.face(), crate::Face::Panel, "{key}");
        assert_eq!(bench.active().as_deref(), Some("a"), "{key}");
        assert!(bench.shows("header five"), "{key}");
    }
    bench.keys("escape");
    assert!(!bench.shows("header five"));
    assert_eq!(bench.face(), crate::Face::Panel);

    let header_spot = point(px(500.0), px(10.0));
    bench.cx.simulate_event(gpui::MouseDownEvent {
        position: header_spot,
        modifiers: gpui::Modifiers::default(),
        button: gpui::MouseButton::Right,
        click_count: 1,
        first_mouse: false,
    });
    bench.cx.simulate_event(gpui::MouseUpEvent {
        position: header_spot,
        modifiers: gpui::Modifiers::default(),
        button: gpui::MouseButton::Right,
        click_count: 1,
    });
    bench.redraw();
    assert!(bench.shows("紧凑"));

    bench.keys("tab");
    swipe(&mut bench);
    for key in ["right", "alt-2", "ctrl-tab", "up"] {
        bench.keys(key);
        assert_eq!(bench.face(), crate::Face::Panel, "{key}");
        assert_eq!(bench.active().as_deref(), Some("a"), "{key}");
        assert!(bench.shows("紧凑"), "{key}");
    }
    bench.keys("escape");
    assert!(!bench.shows("紧凑"));
    assert_eq!(bench.face(), crate::Face::Panel);
}

use app_kit::{Lang, Spec, Theme};
use app_shell_core::{pages::size::PanelSize, settings::IslandSettings};
use gpui::{TestAppContext, point, px};

use super::{Bench, Button, Deed, NO, Notice, OpenedBy, approval, bench, key};
use crate::tests::page;

fn request() -> Notice {
    let mut card = approval("long");
    card.banner.body = "workspace".into();
    card.banner.buttons.push(Button {
        label: "Answer in the terminal".into(),
        action: "back".into(),
        shortcut: "Ctrl+Alt+E".into(),
        ..Button::default()
    });
    card
}

fn panel(bench: &mut Bench<'_>, width: f64, height: f64) {
    bench.ask(|island, _, cx| {
        let mut settings = IslandSettings::default();
        settings.page_sizes.insert("a".into(), PanelSize { width, height });
        island.set_settings(settings, cx);
    });
    bench.redraw();
}

fn page_room(bench: &mut Bench<'_>) -> f32 {
    bench.ask(|island, _, _| island.scroll.bounds().size.height.into())
}

#[gpui::test]
fn paging_keeps_the_first_screen_clear_and_the_last_page_read(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.notify_user(request(), window, cx));
    bench.wait(1_000);
    let (_, _, _, bottom) = bench.sides("往下还有").unwrap();
    let (left, top, _, _) = bench.sides("view a long").unwrap();
    assert!(bottom <= top);
    bench.press("往下还有");
    assert!(bench.sides("view a long").unwrap().1 < top);
    assert!(bench.host.read.take().is_empty());
    bench.wheel(point(px(left as f32 + 10.0), px(top as f32 + 20.0)), -2_000.0);
    assert!(!bench.shows("往下还有"));
    assert_eq!(bench.host.read.take(), [("long".into(), true)]);
    bench.wheel(point(px(left as f32 + 10.0), px(top as f32 + 20.0)), 2_000.0);
    assert!(bench.shows("往下还有"));
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(600);
    panel(&mut bench, 480.0, 320.0);
    bench.ask(|_, _, cx| Theme::new(&Spec { font_scale: 1.25, ..Spec::default() }).install(cx));
    bench.redraw();
    assert!(bench.host.read.take().is_empty());
    assert!(!bench.nodes().iter().find(|n| n.label() == Some("allow")).unwrap().is_disabled());
}

#[gpui::test]
fn a_request_leaves_a_control_or_returns_to_the_same_scroll_position(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        let mut tall = page("a");
        tall.title = "tall".into();
        island.set_pages(vec![tall], cx);
        island.open_at(Some("a"), OpenedBy::Click, window, cx);
    });
    bench.wait(1_000);
    bench.keys("pagedown");
    let offset = |bench: &mut Bench<'_>| bench.ask(|island, _, _| island.scroll.offset().y);
    let before = offset(&mut bench);
    let full = page_room(&mut bench);
    assert!(before < px(0.0));
    bench.deeds();
    bench.ask(|island, window, cx| island.notify_user(request(), window, cx));
    bench.wait(1_000);
    let shared = page_room(&mut bench);
    assert!(shared >= 28.0 && shared < full);
    let (left, top, _, _) = bench.sides("view a long").unwrap();
    bench.wheel(point(px(left as f32 + 12.0), px(top as f32 + 10.0)), -50.0);
    assert!(bench.sides("view a long").unwrap().1 < top);
    assert_eq!(offset(&mut bench), before);
    bench.ask(|_, _, cx| Theme::new(&Spec {
        lang: Lang::En,
        font_scale: 1.25,
        ..Spec::default()
    }).install(cx));
    panel(&mut bench, 480.0, 240.0);
    bench.wait(1_000);
    assert_eq!(bench.active().as_deref(), Some("a"));
    assert!(!bench.shows("inside a"));
    assert!(bench.shows("allow") && bench.shows("deny") && bench.shows("Answer in the terminal"));
    assert!(bench.host.read.take().is_empty());
    assert!(key(&mut bench, NO));
    bench.wait(1_000);
    assert!(bench.shows("inside a"));
    assert!(page_room(&mut bench) > shared);
    assert_eq!(offset(&mut bench), before);
    bench.ask(|_, _, cx| Theme::new(&Spec::default()).install(cx));
    panel(&mut bench, 800.0, 320.0);
    bench.wait(1_000);
    assert_eq!(page_room(&mut bench), full);
    assert!(!bench.deeds().iter().any(|deed| matches!(deed, Deed::PageSeen { .. })));
}

#[gpui::test]
fn an_editor_gets_its_focus_and_draft_back_when_a_request_is_withdrawn(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        let mut settings = IslandSettings::default();
        settings.page_sizes.insert("box".into(), PanelSize { width: 480.0, height: 240.0 });
        island.set_settings(settings, cx);
        island.set_pages(vec![page("box")], cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    bench.wait(1_000);
    bench.press("search box");
    bench.keys("a");
    let before = bench.cx.update(|window, cx| window.focused(cx));
    assert!(before.is_some());
    bench.ask(|island, window, cx| island.notify_user(request(), window, cx));
    bench.wait(1_000);
    assert!(!bench.shows("search box"));
    bench.press("往下还有");
    bench.ask(|island, window, cx| island.withdraw("a", "long", window, cx));
    bench.wait(1_000);
    assert_eq!(bench.cx.update(|window, cx| window.focused(cx)), before);
    bench.keys("b");
    let nodes = bench.nodes();
    let editor = nodes.iter().find(|n| n.label() == Some("search box")).unwrap();
    assert_eq!(editor.value(), Some("ab"));
}

#[gpui::test]
fn a_plain_request_needs_the_last_line_and_reports_read_only_once(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut card = approval("text");
    card.banner.has_view = false;
    let word = "W".repeat(26);
    card.banner.body = [word.as_str(); 4].join(" ");
    let text = format!("title text {}", card.banner.body);
    let resize = |bench: &mut Bench<'_>, height| {
        bench.ask(|island, _, cx| island.set_room(crate::Room { width: 1000.0, height }, cx));
        bench.wait(1_000);
    };
    let short = 176.0;
    resize(&mut bench, short);
    bench.ask(|island, window, cx| island.notify_user(card, window, cx));
    bench.wait(1_000);
    assert!(bench.shows(&text));
    assert!(bench.shows("往下还有"));
    assert!(bench.nodes().iter().find(|n| n.label() == Some("allow")).unwrap().is_disabled());
    assert!(bench.host.read.take().is_empty());
    resize(&mut bench, 567.0);
    assert!(!bench.shows("往下还有"));
    assert_eq!(bench.host.read.take(), [("text".into(), true)]);
    resize(&mut bench, short);
    assert!(bench.shows("往下还有"));
    bench.press("往下还有");
    assert!(!bench.shows("往下还有"));
    assert!(bench.host.read.take().is_empty());
}

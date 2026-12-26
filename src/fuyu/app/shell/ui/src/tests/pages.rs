use app_shell_core::{
    arbiter::attention::{Cause, DISMISSALS, Refused},
    open::session::OpenedBy,
    settings::IslandSettings,
};
use gpui::{SharedString, TestAppContext, point, px};

use super::{Bench, bench, page};
use crate::{Deed, Face, HeaderEntry, PageEntry, Standing};

fn opened(cx: &mut TestAppContext) -> Bench<'_> {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    bench
}

fn seen(key: &'static str, seen: bool) -> Deed {
    Deed::PageSeen {
        key: key.into(),
        seen,
    }
}

#[gpui::test]
fn tabs_arrows_and_shortcuts_turn_the_page(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    assert_eq!(bench.active().as_deref(), Some("a"));
    bench.press("page c");
    assert_eq!(bench.active().as_deref(), Some("c"));
    bench.press("上一页：page b");
    assert_eq!(bench.active().as_deref(), Some("b"));
    assert_eq!(bench.face(), Face::Panel);
    bench.press("下一页：page c");
    assert_eq!(bench.active().as_deref(), Some("c"));
    for (key, page) in [
        ("alt-1", "a"),
        ("right", "b"),
        ("left", "a"),
        ("ctrl-tab", "b"),
        ("ctrl-shift-tab", "a"),
    ] {
        bench.keys(key);
        assert_eq!(bench.active().as_deref(), Some(page), "{key}");
    }
    assert_eq!(bench.face(), Face::Panel);
    bench.keys("up");
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn every_choice_of_modifiers_turns_to_a_page_with_a_digit(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let mac = cfg!(target_os = "macos");
    for (choice, second, third) in [
        ("Alt", "alt-2", "alt-3"),
        ("Ctrl", "ctrl-2", "ctrl-3"),
        ("Ctrl+Alt", "ctrl-alt-2", "ctrl-alt-3"),
        ("Alt+Shift", if mac { "alt-@" } else { "alt-shift-2" }, if mac { "alt-#" } else { "alt-shift-3" }),
        ("Ctrl+Shift", if mac { "ctrl-@" } else { "ctrl-shift-2" }, if mac { "ctrl-#" } else { "ctrl-shift-3" }),
    ] {
        let settings = IslandSettings {
            digits: choice.into(),
            ..IslandSettings::default()
        };
        bench.ask(|island, window, cx| {
            island.set_settings(settings, cx);
            island.go("a", window, cx);
        });
        for (key, page) in [(second, "b"), (third, "c")] {
            bench.keys(key);
            assert_eq!(bench.active().as_deref(), Some(page), "{key} for {choice}");
        }
    }
}

#[gpui::test]
fn arrows_stay_in_a_filled_text_box_and_leave_an_empty_one(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let pages = vec![page("a"), page("box"), page("c")];
    bench.ask(|island, window, cx| {
        island.set_pages(pages, cx);
        island.go("box", window, cx);
    });
    bench.wait(1_000);
    bench.keys("h i");
    for key in ["right", "left", "left", "left", "up"] {
        bench.keys(key);
        assert_eq!(bench.active().as_deref(), Some("box"), "{key}");
        assert_eq!(bench.face(), Face::Panel, "{key}");
    }
    bench.keys("delete delete right");
    assert_eq!(bench.active().as_deref(), Some("c"));
}

#[gpui::test]
fn keys_still_arrive_after_leaving_a_page_that_held_the_focus(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let pages = vec![page("a"), page("box"), page("c")];
    bench.ask(|island, window, cx| {
        island.set_pages(pages, cx);
        island.go("box", window, cx);
    });
    bench.wait(1_000);
    for (key, page) in [("ctrl-tab", "c"), ("ctrl-tab", "a"), ("ctrl-tab", "box"), ("ctrl-shift-tab", "a"), ("alt-3", "c")] {
        bench.keys(key);
        bench.wait(1_000);
        assert_eq!(bench.active().as_deref(), Some(page), "{key} to {page}");
    }
}

#[gpui::test]
fn the_host_hears_which_page_is_on_screen(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let last = |key: &'static str| Deed::LastPage { key: key.into() };
    assert_eq!(bench.deeds(), [last("a"), seen("a", true)]);
    bench.ask(|island, window, cx| island.go("b", window, cx));
    assert_eq!(
        bench.deeds(),
        [last("b"), seen("a", false), seen("b", true)]
    );
    bench.ask(|island, window, cx| island.fold(window, cx));
    assert_eq!(bench.deeds(), [seen("b", false)]);
}

#[gpui::test]
fn it_opens_where_it_was_left_and_forgets_a_page_that_is_gone(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.ask(|island, window, cx| {
        island.go("b", window, cx);
        island.fold(window, cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    assert_eq!(bench.active().as_deref(), Some("b"));
    bench.ask(|island, _, cx| island.set_pages(vec![page("a"), page("c")], cx));
    assert_eq!(bench.active().as_deref(), Some("a"));
    bench.ask(|island, _, cx| island.set_pages(Vec::new(), cx));
    assert_eq!(bench.face(), Face::Panel);
    assert!(bench.shows("还没有插件"));
}

#[gpui::test]
fn a_page_whose_plugin_is_not_there_says_so_and_can_be_retried(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let standing = |standing| {
        vec![PageEntry {
            standing,
            ..page("a")
        }]
    };
    bench.ask(|island, _, cx| island.set_pages(standing(Standing::Starting), cx));
    assert!(bench.shows("加载中") && !bench.shows("inside a"));
    bench.ask(|island, _, cx| island.set_pages(standing(Standing::Stuck), cx));
    assert!(bench.shows("没反应"));
    bench.deeds();
    bench.press("重试");
    let retry = Deed::Retry { plugin: "a".into() };
    assert_eq!(bench.deeds(), [retry]);
}

#[gpui::test]
fn a_plugin_opens_only_its_own_page_and_loses_that_when_it_is_folded_away(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let jump = |bench: &mut Bench<'_>, page: &str| {
        bench.ask(|island, window, cx| island.jump("b", page, Cause::Plugin, window, cx))
    };
    assert_eq!(jump(&mut bench, "a"), Err(Refused::NotItsPage));
    assert_eq!(bench.face(), Face::Bar);
    for _ in 0..DISMISSALS {
        assert_eq!(jump(&mut bench, "b"), Ok(()));
        assert_eq!(bench.active().as_deref(), Some("b"));
        bench.ask(|island, window, cx| island.fold(window, cx));
    }
    assert_eq!(jump(&mut bench, "b"), Err(Refused::Demoted));
}

fn tall(key: &'static str) -> PageEntry {
    PageEntry {
        title: "tall".into(),
        ..page(key)
    }
}

#[gpui::test]
fn the_up_key_first_goes_back_to_the_top_of_the_page(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.ask(|island, window, cx| {
        island.set_pages(vec![tall("a"), page("b")], cx);
        island.go("a", window, cx);
    });
    bench.redraw();
    bench.wheel(point(px(500.0), px(200.0)), -300.0);
    assert!(bench.ask(|island, _, _| island.scroll.offset().y) < px(-100.0));
    bench.keys("up");
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.ask(|island, _, _| island.scroll.offset().y), px(0.0));
    bench.keys("up");
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn one_page_alone_has_nothing_beside_it(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    assert!(bench.shows("下一页：page b") && bench.shows("上一页：page c"));
    bench.ask(|island, _, cx| island.set_pages(vec![page("a")], cx));
    assert!(!bench.shows("下一页：page a"));
}

#[gpui::test]
fn the_settings_button_is_there_with_and_without_pages(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.press("设置");
    bench.ask(|island, _, cx| island.set_pages(Vec::new(), cx));
    bench.wait(1_000);
    bench.press("设置");
    assert_eq!(bench.host.settings.get(), 2);
}

#[gpui::test]
fn a_header_button_shows_only_on_its_pages_and_the_host_hears_which_ones_show(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    let header = |key: &'static str, pages: &[&'static str]| HeaderEntry {
        key: key.into(),
        plugin: key.into(),
        pages: pages.iter().map(|page| (*page).into()).collect(),
    };
    let headers = vec![header("all", &[]), header("only", &["b"])];
    bench.ask(|island, _, cx| island.set_headers(headers, cx));
    assert!(bench.host.headers.take().is_empty());
    bench.ask(|island, window, cx| island.open_at(Some("a"), OpenedBy::Click, window, cx));
    bench.wait(1_000);
    assert!(bench.shows("header all") && !bench.shows("header only"));
    bench.ask(|island, window, cx| island.go("b", window, cx));
    assert!(bench.shows("header all") && bench.shows("header only"));
    bench.ask(|island, window, cx| island.plugin_stopped("all", window, cx));
    assert!(!bench.shows("header all") && bench.shows("header only"));
    bench.ask(|island, window, cx| island.fold(window, cx));
    let seen = |keys: &[&'static str]| {
        keys.iter()
            .map(|key| SharedString::from(*key))
            .collect::<Vec<_>>()
    };
    let heard = [&["all"][..], &["only", "all"], &["only"], &[]].map(seen);
    assert_eq!(bench.host.headers.take(), heard);
}

#[gpui::test]
fn hiding_a_manual_panel_stops_and_restores_the_page_and_header(cx: &mut TestAppContext) {
    let mut bench = super::bench_with(cx, IslandSettings {
        collapse: app_shell_core::open::collapse::CollapseMode::Manual,
        ..IslandSettings::default()
    });
    bench.ask(|island, window, cx| {
        island.set_headers(vec![HeaderEntry { key: "all".into(), plugin: "one".into(), pages: Vec::new() }], cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    bench.wait(1000);
    bench.deeds();
    bench.host.headers.take();
    bench.ask(|island, window, cx| island.show(false, window, cx));
    assert!(bench.deeds().contains(&seen("a", false)));
    assert_eq!(bench.host.headers.take(), [Vec::<SharedString>::new()]);
    bench.ask(|island, window, cx| island.show(true, window, cx));
    assert!(bench.deeds().contains(&seen("a", true)));
    assert_eq!(bench.host.headers.take(), [vec![SharedString::from("all")]]);
}

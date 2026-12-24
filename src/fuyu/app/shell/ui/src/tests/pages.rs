use app_shell_core::{
    arbiter::attention::{Cause, DISMISSALS, Refused},
    open::session::OpenedBy,
};
use gpui::TestAppContext;

use super::{Bench, bench, page};
use crate::{Deed, Face, PageEntry, Standing};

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
    bench.press("上一页");
    assert_eq!(bench.active().as_deref(), Some("b"));
    assert_eq!(bench.face(), Face::Panel);
    bench.press("下一页");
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

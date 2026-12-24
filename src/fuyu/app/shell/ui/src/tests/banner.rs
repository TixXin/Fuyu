use app_shell_core::{
    arbiter::{
        attention::{Cause, Refused},
        banner::{Banner, Closed, USUAL_MS},
        desk::Reply,
        lane::Lane,
    },
    open::session::OpenedBy,
};
use gpui::TestAppContext;

use super::{AWAY, BAR, bench, notice};
use crate::{Deed, Face, Notice};

fn closed(plugin: &str, id: &str, why: Closed) -> Deed {
    Deed::BannerClosed {
        plugin: plugin.to_owned(),
        id: id.to_owned(),
        why,
    }
}

fn shown(plugin: &str, id: &str) -> Deed {
    Deed::BannerShown {
        plugin: plugin.to_owned(),
        id: id.to_owned(),
    }
}

#[gpui::test]
fn a_banner_shows_leaves_by_itself_and_the_next_one_follows(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let first = bench.ask(|island, window, cx| island.notify_user(notice("a", "1"), window, cx));
    let second = bench.ask(|island, window, cx| island.notify_user(notice("b", "2"), window, cx));
    assert_eq!((first, second), (Reply::Shown, Reply::Queued { ahead: 1 }));
    assert_eq!(bench.face(), Face::Card);
    bench.wait(500);
    assert!(bench.shows("go 1") && !bench.shows("go 2"));
    bench.wait(USUAL_MS as u64 + 50);
    assert!(bench.shows("go 2"));
    bench.wait(USUAL_MS as u64 + 50);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    let expired = Closed::Expired;
    assert_eq!(
        bench.deeds(),
        [
            shown("a", "1"),
            closed("a", "1", expired),
            shown("b", "2"),
            closed("b", "2", expired)
        ]
    );
}

#[gpui::test]
fn answering_and_dismissing_are_told_apart(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.notify_user(notice("a", "1"), window, cx);
        island.notify_user(notice("a", "2"), window, cx);
    });
    bench.wait(500);
    bench.deeds();
    bench.press("go 1");
    let pressed = Deed::BannerPressed {
        plugin: "a".to_owned(),
        id: "1".to_owned(),
        action: "go".to_owned(),
    };
    assert_eq!(
        bench.deeds(),
        [pressed, closed("a", "1", Closed::Acted), shown("a", "2")]
    );
    bench.wait(1_000);
    bench.press("知道了");
    assert_eq!(bench.deeds(), [closed("a", "2", Closed::Dismissed)]);
}

#[gpui::test]
fn the_pointer_keeps_a_banner_and_does_not_open_the_island(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.notify_user(notice("a", "1"), window, cx));
    bench.wait(500);
    bench.move_to(BAR);
    bench.wait(USUAL_MS as u64 * 2);
    assert_eq!(bench.face(), Face::Card);
    bench.move_to(AWAY);
    bench.wait(USUAL_MS as u64);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn a_banner_is_drawn_inside_an_open_island(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.unfold(OpenedBy::Click, window, cx);
        let asked = Notice {
            banner: Banner {
                lane: Lane::NeedsYou,
                cause: Cause::NeedsAnswer,
                has_view: true,
                ..notice("a", "1").banner
            },
            ..Notice::default()
        };
        island.notify_user(asked, window, cx);
    });
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    assert!(bench.shows("go 1") && bench.shows("view a 1") && bench.shows("inside a"));
}

#[gpui::test]
fn too_many_banners_are_refused_and_leave_nothing_behind(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let replies = bench.ask(|island, window, cx| {
        ["1", "2", "3", "4"].map(|id| island.notify_user(notice("a", id), window, cx))
    });
    assert!(matches!(replies[3], Reply::Refused(Refused::Quota { .. })));
    bench.ask(|island, window, cx| island.plugin_stopped("a", window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn a_button_that_makes_you_wait_waits_again_on_the_next_banner(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let guarded = |id: &str| {
        let mut notice = notice("a", id);
        notice.banner.buttons[0].delay_ms = 500;
        notice
    };
    let presses = |bench: &mut super::Bench| {
        let pressed = |deed: &Deed| matches!(deed, Deed::BannerPressed { .. });
        bench.deeds().iter().filter(|deed| pressed(deed)).count()
    };
    bench.ask(|island, window, cx| island.notify_user(guarded("1"), window, cx));
    bench.ask(|island, window, cx| island.notify_user(guarded("2"), window, cx));
    for name in ["go 1", "go 2"] {
        bench.wait(100);
        bench.wait(300);
        bench.press(name);
        assert_eq!(presses(&mut bench), 0);
        bench.wait(250);
        bench.press(name);
        assert_eq!(presses(&mut bench), 1);
    }
}

fn asking(id: &str) -> Notice {
    let mut asking = notice("a", id);
    asking.banner.lane = Lane::NeedsYou;
    asking.banner.has_view = true;
    asking
}

#[gpui::test]
fn a_long_card_scrolls_and_counts_as_read_at_its_end(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.notify_user(asking("long"), window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Card);
    assert!(bench.shows("go long") && bench.shows("往下还有"));
    assert_eq!(bench.host.read.take(), []);
    bench.wheel(BAR + gpui::point(gpui::px(0.0), gpui::px(80.0)), -200.0);
    bench.wait(100);
    assert_eq!(bench.host.read.take(), []);
    let mut pages = 0;
    while bench.ask(|island, _, cx| island.page_card(cx)) {
        bench.wait(100);
        pages += 1;
        assert!(pages < 9);
    }
    assert!(pages > 1);
    assert_eq!(bench.host.read.take(), [("long".to_owned(), true)]);
    assert!(!bench.shows("往下还有"));
}

#[gpui::test]
fn a_short_card_is_read_as_soon_as_it_is_drawn_and_each_card_is_read_anew(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.notify_user(asking("short"), window, cx);
        island.notify_user(asking("long"), window, cx);
    });
    bench.wait(1_000);
    assert_eq!(bench.host.read.take(), [("short".to_owned(), true)]);
    assert!(!bench.ask(|island, _, cx| island.page_card(cx)));
    bench.press("go short");
    bench.wait(1_000);
    assert!(bench.shows("go long"));
    assert_eq!(bench.host.read.take(), []);
    assert!(bench.ask(|island, _, cx| island.page_card(cx)));
}

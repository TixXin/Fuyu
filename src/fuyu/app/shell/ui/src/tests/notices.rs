use std::rc::Rc;

use app_shell_core::arbiter::{
    attention::{Cause, Refused},
    banner::Closed,
    desk::Reply,
    lane::Lane,
    notices::{Mode, Notices, Route},
};
use app_shell_native::{Pixels as Area, Point as Spot, Screen};
use gpui::TestAppContext;

use super::{Bench, bench, notice};
use crate::{Deed, Face, Ground, Notice};

fn configure(bench: &mut Bench<'_>, settings: Notices) {
    bench.ask(|island, window, cx| island.configure_notices(settings, Default::default(), window, cx));
}

fn simple() -> Notice {
    let mut made = notice("b", "inbox");
    made.banner.buttons.clear();
    made.banner.body = "new mail".into();
    made
}

#[gpui::test]
fn paused_messages_reach_the_preview_once_and_open_the_right_page(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut settings = Notices { mode: Mode::Line, paused: true, quiet_button: true, ..Notices::default() };
    configure(&mut bench, settings.clone());
    let reply = bench.ask(|island, window, cx| island.notify_user(simple(), window, cx));
    assert_eq!(reply, Reply::Queued { ahead: 0 });
    bench.wait(500);
    assert!(bench.shows("恢复提醒"));
    assert!(!bench.shows("title inbox new mail"));
    settings.paused = false;
    configure(&mut bench, settings);
    bench.wait(500);
    assert_eq!(bench.face(), Face::Bar);
    bench.press("title inbox new mail");
    assert_eq!(bench.active().as_deref(), Some("b"));
    assert_eq!(bench.ask(|island, window, cx| island.notify_user(simple(), window, cx)), Reply::Nowhere);
}

#[gpui::test]
fn the_panel_folds_on_time_and_a_second_message_does_not_force_it_open(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    configure(&mut bench, Notices { mode: Mode::Panel, ..Notices::default() });
    bench.ask(|island, window, cx| island.notify_user(simple(), window, cx));
    bench.wait(6_000);
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.active().as_deref(), Some("b"));
    bench.wait(2_500);
    assert_eq!(bench.face(), Face::Bar);
    bench.ask(|island, window, cx| island.notify_user(notice("b", "second"), window, cx));
    bench.wait(500);
    assert_eq!(bench.face(), Face::Card);
}

#[gpui::test]
fn a_side_hint_expires_after_two_seconds_and_never_hides_actions(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut settings = Notices::default();
    settings.routes.insert("b#inbox".into(), Route { flash: true, ..Route::default() });
    configure(&mut bench, settings);
    bench.ask(|island, window, cx| island.notify_user(simple(), window, cx));
    bench.wait(500);
    assert_eq!(bench.face(), Face::Bar);
    assert!(bench.shows("title inbox new mail"));
    bench.wait(1_600);
    assert!(!bench.shows("title inbox new mail"));
    bench.ask(|island, window, cx| island.notify_user(notice("b", "inbox"), window, cx));
    bench.wait(500);
    assert!(bench.shows("go inbox"));
}

#[gpui::test]
fn folding_a_panel_is_one_dismissal_and_does_not_show_it_as_a_banner(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    configure(&mut bench, Notices { mode: Mode::Panel, ..Notices::default() });
    for (index, id) in ["one", "two", "three"].into_iter().enumerate() {
        bench.ask(|island, window, cx| island.notify_user(notice("a", id), window, cx));
        bench.wait(500);
        assert_eq!(bench.face(), Face::Panel);
        bench.ask(|island, window, cx| island.fold(window, cx));
        bench.wait(500);
        assert_eq!(bench.face(), Face::Bar);
        assert_eq!(bench.ask(|island, _, _| island.desk().demotion("a").is_some()), index == 2);
        bench.wait(30_000);
    }
}

fn plain_on(plugin: &str, id: &str, page: &str) -> Notice {
    let mut made = notice(plugin, id);
    made.banner.buttons.clear();
    made.page = Some(page.to_owned().into());
    made
}

fn closed_deeds(bench: &Bench<'_>) -> Vec<(String, Closed)> {
    bench
        .deeds()
        .into_iter()
        .filter_map(|deed| match deed {
            Deed::BannerClosed { id, why, .. } => Some((id, why)),
            _ => None,
        })
        .collect()
}

#[gpui::test]
fn turning_off_merged_sources_keeps_remaining_items_and_updates_target_page(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut settings = Notices { merges: true, missed: true, ..Notices::default() };
    configure(&mut bench, settings.clone());
    for (id, page) in [("one", "a"), ("two", "b"), ("three", "c")] {
        bench.ask(|island, window, cx| island.notify_user(plain_on("b", id, page), window, cx));
    }
    bench.wait(500);
    assert!(bench.says("3 条新提醒"));
    bench.deeds();

    settings.set_source("b", "one", Some(false));
    configure(&mut bench, settings.clone());
    bench.wait(300);
    assert_eq!(closed_deeds(&bench), [("one".to_owned(), Closed::Withdrawn)]);
    assert!(bench.says("2 条新提醒"));
    assert!(bench.says("title three") && bench.says("title two") && !bench.says("title one"));

    settings.set_source("b", "three", Some(false));
    configure(&mut bench, settings.clone());
    bench.wait(300);
    assert_eq!(closed_deeds(&bench), [("three".to_owned(), Closed::Withdrawn)]);
    assert!(bench.says("title two") && !bench.says("2 条新提醒") && !bench.says("title three"));
    bench.ask(|island, window, cx| island.open_banner("b", "two", window, cx));
    assert_eq!(bench.active().as_deref(), Some("b"));
    bench.ask(|island, window, cx| island.fold(window, cx));
    bench.wait(300);
    bench.deeds();

    settings.set_source("b", "one", None);
    settings.set_source("b", "three", None);
    configure(&mut bench, settings.clone());
    bench.wait(16_000);
    assert_eq!(bench.face(), Face::Bar);
    assert!(closed_deeds(&bench).is_empty());

    for (id, page) in [("one", "a"), ("two", "b"), ("three", "c")] {
        bench.ask(|island, window, cx| island.notify_user(plain_on("b", id, page), window, cx));
    }
    bench.wait(500);
    assert!(bench.says("3 条新提醒"));
    bench.deeds();

    settings.set_source("b", "two", Some(false));
    configure(&mut bench, settings.clone());
    bench.wait(300);
    assert_eq!(closed_deeds(&bench), [("two".to_owned(), Closed::Withdrawn)]);
    assert!(bench.says("2 条新提醒"));
    assert!(bench.says("title three") && bench.says("title one") && !bench.says("title two"));

    settings.set_source("b", "three", Some(false));
    configure(&mut bench, settings.clone());
    bench.wait(300);
    assert_eq!(closed_deeds(&bench), [("three".to_owned(), Closed::Withdrawn)]);
    assert!(bench.says("title one") && !bench.says("2 条新提醒") && !bench.says("title three"));
    bench.ask(|island, window, cx| island.open_banner("b", "one", window, cx));
    assert_eq!(bench.active().as_deref(), Some("a"));
    bench.ask(|island, window, cx| island.fold(window, cx));

    settings.set_source("b", "one", Some(false));
    configure(&mut bench, settings.clone());
    bench.wait(300);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn turning_off_waiting_pointer_and_request_sources_reports_the_right_reason(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut settings = Notices { merges: true, waits: true, ..Notices::default() };
    configure(&mut bench, settings.clone());
    bench.host.idle_ms.set(Some(0.0));
    for (id, page) in [("one", "a"), ("two", "b"), ("three", "c")] {
        let reply = bench.ask(|island, window, cx| island.notify_user(plain_on("b", id, page), window, cx));
        assert_eq!(reply, Reply::Queued { ahead: 0 });
    }
    let solo = bench.ask(|island, window, cx| island.notify_user(plain_on("a", "solo", "a"), window, cx));
    assert_eq!(solo, Reply::Queued { ahead: 1 });
    bench.deeds();

    settings.set_source("b", "one", Some(false));
    settings.set_source("b", "two", Some(false));
    settings.set_source("a", "solo", Some(false));
    configure(&mut bench, settings.clone());
    let mut gone = closed_deeds(&bench);
    gone.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        gone,
        [
            ("one".to_owned(), Closed::Withdrawn),
            ("solo".to_owned(), Closed::Withdrawn),
            ("two".to_owned(), Closed::Withdrawn),
        ]
    );
    let refused = bench.ask(|island, window, cx| island.notify_user(plain_on("a", "solo", "a"), window, cx));
    assert_eq!(refused, Reply::Refused(Refused::SwitchedOff));

    bench.host.idle_ms.set(Some(2_500.0));
    bench.wait(400);
    bench.wait(600);
    assert!(bench.says("title three") && !bench.says("title one") && !bench.says("title two"));
    assert!(!bench.says("title solo"));
    bench.ask(|island, window, cx| island.withdraw("b", "three", window, cx));
    bench.deeds();

    let area = Area::new(0, 0, 1200, 800);
    let ground = Ground {
        screens: Rc::new(move || vec![Screen { id: "main".into(), area, work: area, primary: true, scale: 1.0, notch: None }]),
        cursor: Rc::new(|| Some(Spot { x: 200, y: 200 })),
    };
    bench.ask(|island, _, cx| island.set_ground(ground, cx));
    bench.host.idle_ms.set(Some(100.0));
    let mut pointer_settings = Notices { mode: Mode::Pointer, ..Notices::default() };
    configure(&mut bench, pointer_settings.clone());
    let mut tip = plain_on("b", "tip", "b");
    tip.banner.near_pointer = true;
    let reply = bench.ask(|island, window, cx| island.notify_user(tip, window, cx));
    assert_eq!(reply, Reply::Shown);
    bench.deeds();
    pointer_settings.set_source("b", "tip", Some(false));
    configure(&mut bench, pointer_settings.clone());
    assert_eq!(closed_deeds(&bench), [("tip".to_owned(), Closed::Withdrawn)]);
    bench.wait(5_000);
    assert!(closed_deeds(&bench).is_empty());

    let mut req = notice("b", "ask");
    req.banner.lane = Lane::NeedsYou;
    req.banner.cause = Cause::NeedsAnswer;
    req.banner.has_view = true;
    bench.ask(|island, window, cx| island.notify_user(req, window, cx));
    bench.wait(500);
    bench.deeds();
    pointer_settings.set_source("b", "ask", Some(false));
    configure(&mut bench, pointer_settings.clone());
    assert_eq!(closed_deeds(&bench), [("ask".to_owned(), Closed::HandedBack)]);
    pointer_settings.set_source("b", "ask", None);
    configure(&mut bench, pointer_settings);
    bench.wait(500);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn ambient_banners_are_refused_immediately_without_entering_waiting_merging_or_pointer(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    let settings = Notices { merges: true, waits: true, ..Notices::default() };
    configure(&mut bench, settings);
    bench.host.idle_ms.set(Some(0.0));
    let queued = bench.ask(|island, window, cx| island.notify_user(plain_on("b", "one", "a"), window, cx));
    assert_eq!(queued, Reply::Queued { ahead: 0 });

    let mut ambient = plain_on("b", "two", "b");
    ambient.banner.lane = Lane::Ambient;
    let refused = bench.ask(|island, window, cx| island.notify_user(ambient, window, cx));
    assert_eq!(refused, Reply::Refused(Refused::SwitchedOff));

    bench.host.idle_ms.set(Some(2_500.0));
    bench.wait(1_000);
    assert!(bench.says("title one") && !bench.says("2 条新提醒") && !bench.says("title two"));

    let mut ambient_merge = plain_on("b", "three", "c");
    ambient_merge.banner.lane = Lane::Ambient;
    let refused = bench.ask(|island, window, cx| island.notify_user(ambient_merge, window, cx));
    assert_eq!(refused, Reply::Refused(Refused::SwitchedOff));
    assert!(bench.says("title one") && !bench.says("2 条新提醒"));
    bench.ask(|island, window, cx| island.withdraw("b", "one", window, cx));
    bench.deeds();

    let area = Area::new(0, 0, 1200, 800);
    let ground = Ground {
        screens: Rc::new(move || {
            vec![Screen {
                id: "main".into(),
                area,
                work: area,
                primary: true,
                scale: 1.0,
                notch: None,
            }]
        }),
        cursor: Rc::new(|| Some(Spot { x: 200, y: 200 })),
    };
    bench.ask(|island, _, cx| island.set_ground(ground, cx));
    bench.host.idle_ms.set(Some(100.0));
    configure(&mut bench, Notices { mode: Mode::Pointer, ..Notices::default() });
    let mut ambient_tip = plain_on("b", "tip", "b");
    ambient_tip.banner.lane = Lane::Ambient;
    ambient_tip.banner.near_pointer = true;
    let refused = bench.ask(|island, window, cx| island.notify_user(ambient_tip, window, cx));
    assert_eq!(refused, Reply::Refused(Refused::SwitchedOff));
    assert!(closed_deeds(&bench).is_empty());
}

use app_shell_core::arbiter::{
    desk::Reply,
    notices::{Mode, Notices, Route},
};
use gpui::TestAppContext;

use super::{Bench, bench, notice};
use crate::{Face, Notice};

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

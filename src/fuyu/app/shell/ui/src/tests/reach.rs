use app_kit::text::Span;
use app_shell_core::arbiter::notices::{Mode, Notices};
use gpui::TestAppContext;

use super::{Bench, bench, notice};
use crate::{Deed, Face, LineEntry};

fn serial(bench: &mut Bench<'_>) -> u64 {
    bench.ask(|island, _, _| island.banner_serial())
}

#[gpui::test]
fn reader_open_opens_the_island_even_when_a_line_covers_the_bar(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, _, cx| {
        island.set_lines(
            vec![LineEntry {
                key: "song".into(),
                plugin: "music".into(),
                name: "Music".into(),
                spans: vec![Span::new("Playing")],
                ..LineEntry::default()
            }],
            cx,
        );
    });
    bench.wait(500);
    assert_eq!(bench.face(), Face::Bar);
    bench.ask(|island, window, cx| island.open_from_reader(window, cx));
    bench.wait(500);
    assert_eq!(bench.face(), Face::Panel);
    assert!(bench.host.line_pressed.borrow().is_empty());
}

#[gpui::test]
fn reader_open_banner_opens_the_card_without_hitting_its_view_or_buttons(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut card = notice("b", "alert");
    card.banner.has_view = true;
    card.banner.body.clear();
    bench.ask(|island, window, cx| {
        island.notify_user(card, window, cx);
    });
    bench.wait(500);
    assert_eq!(bench.face(), Face::Card);
    bench.deeds();
    let card_serial = serial(&mut bench);
    bench.ask(|island, window, cx| {
        island.open_banner_from_reader("b", "alert", 0, card_serial, window, cx);
    });
    bench.wait(500);
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.active().as_deref(), Some("b"));
    assert!(
        !bench
            .deeds()
            .iter()
            .any(|deed| matches!(deed, Deed::BannerPressed { action, .. } if action == "go"))
    );
}

#[gpui::test]
fn reader_pull_tag_opens_the_hanging_tag_card(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.configure_notices(
            Notices {
                mode: Mode::Tag,
                ..Notices::default()
            },
            Default::default(),
            window,
            cx,
        );
        island.notify_user(notice("b", "tag-one"), window, cx);
    });
    bench.wait(500);
    assert_eq!(bench.face(), Face::Bar);
    bench.ask(|island, window, cx| {
        island.pull_tag_from_reader(("b".to_owned(), "tag-one".to_owned()), window, cx);
    });
    bench.wait(500);
    assert_eq!(bench.face(), Face::Card);
    assert!(bench.shows("go tag-one"));
}

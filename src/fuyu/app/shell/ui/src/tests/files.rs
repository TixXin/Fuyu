use std::path::PathBuf;

use gpui::{ExternalPaths, FileDropEvent, Pixels, Point, TestAppContext, point, px};

use app_shell_core::{open::session::OpenedBy, settings::IslandSettings};

use super::{AWAY, BAR, Bench, bench, bench_with, page};
use crate::{Face, PageEntry, Standing};

const INSIDE: Point<Pixels> = point(px(500.0), px(120.0));

fn takes(bench: &mut Bench<'_>, keys: &[&str]) {
    let pages = ["a", "b", "c"].map(|key| PageEntry {
        takes_files: keys.contains(&key),
        ..page(key)
    });
    bench.ask(|island, _, cx| island.set_pages(pages.to_vec(), cx));
}

fn opened(bench: &mut Bench<'_>, page: &str) {
    bench.ask(|island, window, cx| island.open_at(Some(page), OpenedBy::Click, window, cx));
    bench.wait(1_000);
}

fn makes_way(bench: &mut Bench<'_>, position: Point<Pixels>) -> bool {
    let paths = ExternalPaths([PathBuf::from("C:/notes.txt")].into_iter().collect());
    bench
        .cx
        .simulate_event(FileDropEvent::Entered { position, paths });
    bench.ask(|island, _, _| island.stands_aside())
}

fn drag(bench: &mut Bench<'_>, position: Point<Pixels>) {
    let paths = ExternalPaths([PathBuf::from("C:/notes.txt")].into_iter().collect());
    bench
        .cx
        .simulate_event(FileDropEvent::Entered { position, paths });
    bench.wait(1_000);
}

fn drag_on(bench: &mut Bench<'_>, position: Point<Pixels>) {
    bench.cx.simulate_event(FileDropEvent::Pending { position });
    bench.wait(1_000);
}

fn leave(bench: &mut Bench<'_>) {
    bench.cx.simulate_event(FileDropEvent::Exited);
    bench.wait(1_000);
}

#[gpui::test]
fn files_over_the_bar_open_the_page_that_takes_them_and_a_drop_hands_them_over(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    takes(&mut bench, &["b"]);
    drag(&mut bench, BAR);
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.active().as_deref(), Some("b"));
    drag_on(&mut bench, INSIDE);
    bench
        .cx
        .simulate_event(FileDropEvent::Submit { position: INSIDE });
    bench.wait(1_000);
    let paths = vec![PathBuf::from("C:/notes.txt")];
    assert_eq!(bench.host.files.take(), [("b".into(), paths)]);
    assert_eq!(bench.face(), Face::Panel);
    bench.move_to(AWAY);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn files_that_leave_put_everything_back(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    takes(&mut bench, &["b"]);
    drag(&mut bench, BAR);
    leave(&mut bench);
    assert_eq!(bench.face(), Face::Bar);

    bench.ask(|island, window, cx| island.tuck_away(window, cx));
    bench.wait(1_000);
    drag(&mut bench, point(px(500.0), px(4.0)));
    assert_eq!(bench.face(), Face::Panel);
    leave(&mut bench);
    assert_eq!(bench.face(), Face::Strip);

    opened(&mut bench, "a");
    drag(&mut bench, INSIDE);
    assert_eq!(bench.active().as_deref(), Some("b"));
    leave(&mut bench);
    assert_eq!(bench.active().as_deref(), Some("a"));
    assert_eq!(bench.host.files.take(), []);
}

#[gpui::test]
fn files_carried_past_the_island_can_be_let_go_beside_it_or_brought_back(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    takes(&mut bench, &["b"]);
    drag(&mut bench, BAR);
    for (position, aside) in [(AWAY, true), (BAR, false)] {
        bench.cx.simulate_event(FileDropEvent::Pending { position });
        assert_eq!(bench.ask(|island, _, _| island.stands_aside()), aside);
    }
    bench.wait(1_000);
    bench
        .cx
        .simulate_event(FileDropEvent::Submit { position: BAR });
    bench.wait(1_000);
    let paths = vec![PathBuf::from("C:/notes.txt")];
    assert_eq!(bench.host.files.take(), [("b".into(), paths)]);
}

#[gpui::test]
fn files_do_nothing_while_nobody_takes_them(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    drag(&mut bench, BAR);
    assert_eq!(bench.face(), Face::Bar);
    bench
        .cx
        .simulate_event(FileDropEvent::Submit { position: BAR });
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    assert_eq!(bench.host.files.take(), []);
}

#[gpui::test]
fn the_first_page_of_the_users_order_that_can_take_files_is_opened(cx: &mut TestAppContext) {
    let mut settings = IslandSettings::default();
    settings.layout.order = ["c", "b", "a"].map(str::to_owned).to_vec();
    settings.layout.set_hidden("c", true);
    let mut bench = bench_with(cx, settings);
    takes(&mut bench, &["a", "b", "c"]);
    drag(&mut bench, BAR);
    assert_eq!(bench.active().as_deref(), Some("b"));
    leave(&mut bench);

    let pages = vec![
        page("a"),
        PageEntry {
            takes_files: true,
            standing: Standing::Stuck,
            ..page("b")
        },
        PageEntry {
            takes_files: true,
            ..page("c")
        },
    ];
    bench.ask(|island, _, cx| {
        island.set_settings(IslandSettings::default(), cx);
        island.set_pages(pages, cx);
    });
    drag(&mut bench, BAR);
    assert_eq!(bench.active().as_deref(), Some("c"));
}

#[gpui::test]
fn an_open_page_that_takes_files_by_itself_stays_and_gets_what_is_dropped(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    takes(&mut bench, &["b"]);
    bench.host.takers.replace(vec!["a"]);
    opened(&mut bench, "a");
    assert!(!makes_way(&mut bench, INSIDE));
    bench.wait(1_000);
    assert_eq!(bench.active().as_deref(), Some("a"));
    bench
        .cx
        .simulate_event(FileDropEvent::Submit { position: INSIDE });
    bench.wait(100);
    let paths = vec![PathBuf::from("C:/notes.txt")];
    assert_eq!(bench.host.files.take(), [("a".into(), paths)]);
}

#[gpui::test]
fn an_open_page_makes_way_only_when_no_page_takes_files(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    opened(&mut bench, "a");
    assert!(makes_way(&mut bench, INSIDE));
}

#[gpui::test]
fn told_not_to_open_the_bar_makes_way_and_an_open_page_still_takes_files(cx: &mut TestAppContext) {
    let settings = IslandSettings {
        opens_for_files: false,
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings);
    takes(&mut bench, &["b"]);
    assert!(makes_way(&mut bench, BAR));
    assert_eq!(bench.face(), Face::Bar);
    leave(&mut bench);

    opened(&mut bench, "b");
    assert!(!makes_way(&mut bench, INSIDE));
    leave(&mut bench);
    assert_eq!(bench.active().as_deref(), Some("b"));

    opened(&mut bench, "a");
    assert!(makes_way(&mut bench, INSIDE));
    assert_eq!(bench.active().as_deref(), Some("a"));
}

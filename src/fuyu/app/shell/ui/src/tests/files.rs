use std::path::PathBuf;

use gpui::{ExternalPaths, FileDropEvent, Pixels, Point, TestAppContext, point, px};

use super::{AWAY, BAR, Bench, bench};
use crate::{Face, Taker};

const INSIDE: Point<Pixels> = point(px(500.0), px(120.0));

fn takes(bench: &mut Bench<'_>, page: Option<&'static str>) {
    let page = page.map(Into::into);
    bench.ask(|island, window, cx| island.set_file_taker(Some(Taker { page }), window, cx));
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
    takes(&mut bench, Some("b"));
    drag(&mut bench, BAR);
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.active().as_deref(), Some("b"));
    drag_on(&mut bench, INSIDE);
    bench
        .cx
        .simulate_event(FileDropEvent::Submit { position: INSIDE });
    bench.wait(1_000);
    let paths = vec![PathBuf::from("C:/notes.txt")];
    assert_eq!(bench.host.files.take(), [(Some("b".into()), paths)]);
    assert_eq!(bench.face(), Face::Panel);
    bench.move_to(AWAY);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn files_that_leave_put_everything_back(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    takes(&mut bench, Some("b"));
    drag(&mut bench, BAR);
    leave(&mut bench);
    assert_eq!(bench.face(), Face::Bar);

    bench.ask(|island, window, cx| island.tuck_away(window, cx));
    bench.wait(1_000);
    drag(&mut bench, point(px(500.0), px(4.0)));
    assert_eq!(bench.face(), Face::Panel);
    leave(&mut bench);
    assert_eq!(bench.face(), Face::Strip);

    bench.ask(|island, window, cx| {
        let by = app_shell_core::open::session::OpenedBy::Click;
        island.open_at(Some("a"), by, window, cx);
    });
    bench.wait(1_000);
    drag(&mut bench, INSIDE);
    assert_eq!(bench.active().as_deref(), Some("b"));
    leave(&mut bench);
    assert_eq!(bench.active().as_deref(), Some("a"));
    assert_eq!(bench.host.files.take(), []);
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
fn with_several_takers_no_page_opens_and_the_drop_names_none(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    takes(&mut bench, None);
    drag(&mut bench, BAR);
    assert_eq!(bench.face(), Face::Bar);
    bench
        .cx
        .simulate_event(FileDropEvent::Submit { position: BAR });
    bench.wait(100);
    let paths = vec![PathBuf::from("C:/notes.txt")];
    assert_eq!(bench.host.files.take(), [(None, paths)]);
}

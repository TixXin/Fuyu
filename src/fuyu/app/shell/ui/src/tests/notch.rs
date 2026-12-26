use app_kit::Tone;
use app_shell_core::{
    bar::lanes::Side, motion::shape::Shape, open::session::OpenedBy, place::Notch,
};
use gpui::{Role, TestAppContext};

use super::{Bench, bench, notice, page, trail};
use crate::{
    Face, HeaderEntry, TrailEntry,
    bar::GAP,
    outline::{SHOULDER, behind, outline},
};

const NOTCH: Notch = Notch::real(200.0, 34.0);
const LEFT: f64 = 400.0;
const RIGHT: f64 = 600.0;

fn with_notch(cx: &mut TestAppContext) -> Bench<'_> {
    let mut bench = bench(cx);
    bench.ask(|island, _, cx| island.set_notch(Some(NOTCH), cx));
    bench.wait(1_000);
    bench
}

fn behind_the_camera(bench: &mut Bench<'_>) -> Vec<String> {
    let scale = bench
        .cx
        .update(|window, _| f64::from(window.scale_factor()));
    let whole = ["浮屿", "展开浮屿", "页面"];
    let nodes = bench.nodes();
    let hidden = nodes.iter().filter_map(|node| {
        let label = node.label().filter(|label| !label.is_empty())?;
        let bounds = node.bounds()?;
        let speaks = matches!(
            node.role(),
            Role::Button | Role::Tab | Role::Label
        );
        let covered = bounds.x0 / scale < RIGHT
            && bounds.x1 / scale > LEFT
            && bounds.y0 / scale < NOTCH.height;
        (speaks && covered && !whole.contains(&label)).then(|| label.to_owned())
    });
    hidden.collect()
}

#[gpui::test]
fn nothing_in_the_open_panel_lies_behind_the_camera(cx: &mut TestAppContext) {
    let mut bench = with_notch(cx);
    let headers = ["1", "2", "3"].map(|key| HeaderEntry {
        key: key.into(),
        plugin: key.into(),
        pages: Vec::new(),
    });
    let pages = [
        "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p",
    ];
    bench.ask(move |island, _, cx| {
        island.set_headers(headers.to_vec(), cx);
        island.set_pages(pages.map(page).to_vec(), cx);
    });
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    bench.redraw();
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(behind_the_camera(&mut bench), Vec::<String>::new());
    let settings = bench.sides("设置").expect("the settings button");
    assert!(settings.0 >= RIGHT && settings.3 <= NOTCH.height, "{settings:?}");
    let inside = bench.sides("inside a").expect("the page");
    assert!(inside.1 >= NOTCH.height, "{inside:?}");
}

#[gpui::test]
fn a_card_begins_below_the_camera(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.notify_user(notice("m", "1"), window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Card);
    let free = bench.sides("go 1").expect("its button").1;
    let above = 12.0;
    bench.ask(|island, _, cx| island.set_notch(Some(NOTCH), cx));
    bench.wait(1_000);
    let moved = bench.sides("go 1").expect("its button").1;
    assert!((moved - free - (NOTCH.height + 8.0 - above)).abs() < 1.0);
    assert_eq!(behind_the_camera(&mut bench), Vec::<String>::new());
}

#[gpui::test]
fn the_items_of_the_closed_island_lie_right_beside_the_camera(cx: &mut TestAppContext) {
    let mut bench = with_notch(cx);
    let left = TrailEntry {
        side: Side::Left,
        ..trail("l", None)
    };
    let right = TrailEntry {
        text: "longer words".into(),
        tone: Tone::Plain,
        ..trail("r", None)
    };
    bench.ask(|island, _, cx| island.set_trail(vec![left, right], cx));
    bench.wait(1_000);
    let left = bench.sides("trail l：some words").expect("the left item");
    let right = bench
        .sides("trail r：longer words")
        .expect("the right item");
    assert!((LEFT - left.2 - GAP).abs() < 1.0, "{left:?}");
    assert!((right.0 - RIGHT - GAP).abs() < 1.0, "{right:?}");
}

#[gpui::test]
fn a_tucked_island_hides_behind_the_camera(cx: &mut TestAppContext) {
    let mut bench = with_notch(cx);
    bench.ask(|island, window, cx| island.tuck_away(window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Strip);
    let (left, top, right, bottom) = bench.sides("浮屿").expect("the island");
    assert!(left >= LEFT && right <= RIGHT && top == 0.0 && bottom <= NOTCH.height);
    assert!(right - left > 150.0 && bottom > 20.0);
}

#[test]
fn the_shoulders_end_where_the_camera_begins() {
    let shoulder = |width: f64| {
        let shape = Shape {
            width,
            height: NOTCH.height,
            radius: 10.0,
        };
        behind(NOTCH, outline(shape, (0.0, 0.0), true)).shoulder
    };
    assert_eq!(shoulder(500.0), SHOULDER);
    assert_eq!(shoulder(210.0), 5.0);
    assert_eq!(shoulder(NOTCH.tucked_size().0), 0.0);
}

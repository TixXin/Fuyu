use super::*;
use app_shell_core::board::layout::Setting;

const NEIGHBOR: (&str, Frame) = ("side", Frame::new(480.0, 352.0, 320.0, 176.0));
const TARGET: Frame = Frame::new(576.0, 400.0, 320.0, 176.0);

fn pair<'a>(cx: &'a mut TestAppContext, first: (&str, Frame)) -> (Bench<'a>, Cards) {
    let mut bench = bench(cx);
    let mut both = cards(&[first, ("main", frame(16.0, 16.0))]);
    for (card, city) in both.items.iter_mut().zip(["Oslo", "Rome"]) {
        card.settings.insert("city".into(), Setting::Text(city.into()));
        card.revision = 7;
    }
    bench.does(|desktop, cx| desktop.set(on(), both.clone(), cx));
    (bench, both)
}

fn check(bench: &mut Bench<'_>, current: &Cards, changes: &[&Cards]) {
    bench.does(|desktop, _| assert_eq!(desktop.cards(), current));
    let deeds = bench.heard.deeds.take();
    let received: Vec<_> = deeds
        .iter()
        .filter_map(|deed| match deed {
            DesktopDeed::Changed(cards) => Some(cards),
            _ => None,
        })
        .collect();
    assert_eq!(received, changes);
}

fn preview(bench: &mut Bench<'_>) {
    bench.drag("2", Act::Move, (54, 54), (2520, 420));
    assert_eq!(bench.at("2"), Some(Pixels::new(2500, 400, 320, 176)));
}

fn moved(mut cards: Cards, target: Frame) -> Cards {
    let second = cards.items.iter_mut().find(|card| card.id == "2").unwrap();
    second.home = Home { id: "side".into(), key: "1920,0:1920x1080".into() };
    second.frame = target;
    cards
}

#[gpui::test]
fn removing_a_copy_keeps_the_other_window_and_its_cross_screen_preview(cx: &mut TestAppContext) {
    let (mut bench, mut expected) = pair(cx, NEIGHBOR);
    let window = bench.window("2");
    preview(&mut bench);
    check(&mut bench, &expected, &[]);

    bench.does(|desktop, cx| desktop.remove("1", cx));
    expected.items.remove(0);
    check(&mut bench, &expected, &[&expected]);
    assert_eq!(bench.at("1"), None);
    assert_eq!(bench.window("2"), window);
    assert_eq!(bench.at("2"), Some(Pixels::new(2500, 400, 320, 176)));

    bench.does(Desktop::drop_it);
    let landed = moved(expected, TARGET);
    check(&mut bench, &landed, &[&landed]);
    assert_eq!(bench.at("2"), Some(Pixels::new(2496, 400, 320, 176)));
    bench.does(Desktop::drop_it);
    check(&mut bench, &landed, &[]);
}

#[gpui::test]
fn removing_from_the_menu_keeps_the_other_resize_anchored(cx: &mut TestAppContext) {
    let (mut bench, mut expected) = pair(cx, NEIGHBOR);
    let bottom = Act::Resize(Grip { across: None, down: Some(Side::End) });
    bench.drag("2", bottom, (120, 288), (120, 384));
    assert_eq!(bench.at("2"), Some(Pixels::new(24, 24, 480, 360)));
    check(&mut bench, &expected, &[]);

    let remove = bench.choice("1", "移除");
    bench.pick(&remove);
    expected.items.remove(0);
    check(&mut bench, &expected, &[&expected]);
    assert_eq!(bench.at("2"), Some(Pixels::new(24, 24, 480, 360)));

    bench.cursor.set(Point { x: 120, y: 432 });
    bench.does(Desktop::carry);
    assert_eq!(bench.at("2"), Some(Pixels::new(24, 24, 480, 408)));
    check(&mut bench, &expected, &[]);
    bench.does(Desktop::drop_it);
    expected.items[0].home.key = "0,0:1920x1080".into();
    expected.items[0].frame = Frame::new(16.0, 16.0, 320.0, 272.0);
    check(&mut bench, &expected, &[&expected]);
    assert_eq!(bench.at("2"), Some(Pixels::new(24, 24, 480, 408)));
}

#[gpui::test]
fn removal_after_release_waits_for_screens_and_ignores_later_motion(cx: &mut TestAppContext) {
    let (mut bench, mut removed) = pair(cx, NEIGHBOR);
    preview(&mut bench);
    removed.items.remove(0);
    bench.cursor.set(Point { x: 54, y: 54 });
    bench.does(|desktop, cx| {
        desktop.look(cx);
        desktop.drop_it(cx);
        desktop.remove("1", cx);
        desktop.carry(cx);
        assert_eq!(desktop.cards(), &removed);
        assert_eq!(desktop.seats["2"].at, Some(Pixels::new(2500, 400, 320, 176)));
    });
    let landed = moved(removed.clone(), TARGET);
    check(&mut bench, &landed, &[&removed, &landed]);
    assert_eq!(bench.at("2"), Some(Pixels::new(2496, 400, 320, 176)));
    bench.does(Desktop::drop_it);
    check(&mut bench, &landed, &[]);
}

#[gpui::test]
fn removing_the_held_copy_discards_its_preview(cx: &mut TestAppContext) {
    let (mut bench, mut expected) = pair(cx, NEIGHBOR);
    preview(&mut bench);
    bench.does(|desktop, cx| {
        desktop.remove("2", cx);
        assert_eq!(desktop.carried(), None);
    });
    expected.items.remove(1);
    check(&mut bench, &expected, &[&expected]);
    bench.does(Desktop::drop_it);
    check(&mut bench, &expected, &[]);
    assert_eq!(bench.at("2"), None);
    assert_eq!(bench.at("1"), Some(Pixels::new(2400, 352, 320, 176)));
}

#[gpui::test]
fn removing_a_missing_card_does_not_change_either_copy_or_interrupt_the_move(cx: &mut TestAppContext) {
    let (mut bench, both) = pair(cx, NEIGHBOR);
    preview(&mut bench);
    bench.does(|desktop, cx| desktop.remove("missing", cx));
    check(&mut bench, &both, &[]);
    assert_eq!(bench.at("2"), Some(Pixels::new(2500, 400, 320, 176)));
    bench.does(Desktop::drop_it);
    let landed = moved(both, frame(576.0, 544.0));
    check(&mut bench, &landed, &[&landed]);
    assert_eq!(bench.at("2"), Some(Pixels::new(2496, 544, 320, 176)));
}

#[gpui::test]
fn removal_before_the_drag_threshold_keeps_the_original_press(cx: &mut TestAppContext) {
    let (mut bench, mut expected) = pair(cx, NEIGHBOR);
    bench.drag("2", Act::Move, (54, 54), (57, 54));
    bench.does(|desktop, cx| {
        desktop.remove("1", cx);
        assert_eq!(desktop.carried(), None);
    });
    expected.items.remove(0);
    check(&mut bench, &expected, &[&expected]);
    assert_eq!(bench.at("2"), Some(Pixels::new(24, 24, 480, 264)));
    bench.cursor.set(Point { x: 2520, y: 420 });
    bench.does(Desktop::carry);
    assert_eq!(bench.at("2"), Some(Pixels::new(2500, 400, 320, 176)));
    bench.does(Desktop::drop_it);
    let landed = moved(expected, TARGET);
    check(&mut bench, &landed, &[&landed]);
    assert_eq!(bench.at("2"), Some(Pixels::new(2496, 400, 320, 176)));
}

#[gpui::test]
fn freeing_the_preferred_position_invalidates_a_displaced_start(cx: &mut TestAppContext) {
    let (mut bench, mut expected) = pair(cx, ("main", frame(16.0, 16.0)));
    assert_eq!(bench.at("2"), Some(Pixels::new(24, 312, 480, 264)));
    bench.drag("2", Act::Move, (54, 342), (2520, 420));
    assert_eq!(bench.at("2"), Some(Pixels::new(2500, 400, 320, 176)));
    bench.does(|desktop, cx| desktop.remove("1", cx));
    expected.items.remove(0);
    check(&mut bench, &expected, &[&expected]);
    assert_eq!(bench.at("2"), Some(Pixels::new(24, 24, 480, 264)));
    bench.does(Desktop::drop_it);
    check(&mut bench, &expected, &[]);
}

#[gpui::test]
fn locking_after_removal_cancels_the_surviving_move_even_after_unlock(cx: &mut TestAppContext) {
    let (mut bench, mut expected) = pair(cx, NEIGHBOR);
    preview(&mut bench);
    bench.does(|desktop, cx| desktop.remove("1", cx));
    expected.items.remove(0);
    check(&mut bench, &expected, &[&expected]);
    assert_eq!(bench.at("2"), Some(Pixels::new(2500, 400, 320, 176)));
    bench.does(|desktop, cx| {
        desktop.set(DesktopSettings { locked: true, ..on() }, expected.clone(), cx);
        desktop.set(on(), expected.clone(), cx);
        desktop.drop_it(cx);
    });
    check(&mut bench, &expected, &[]);
    assert_eq!(bench.at("2"), Some(Pixels::new(24, 24, 480, 264)));
}

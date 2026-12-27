use app_shell_core::board::layout::Setting;

use super::*;

fn take_changes(bench: &Bench<'_>) -> Vec<Cards> {
    bench
        .heard
        .deeds
        .take()
        .into_iter()
        .filter_map(|deed| match deed {
            DesktopDeed::Changed(cards) => Some(cards),
            _ => None,
        })
        .collect()
}

#[gpui::test]
fn first_placement_waits_then_saves_once_while_the_widget_gets_the_visible_size(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    let mut desks = two();
    desks[0].screen.scale = 0.0;
    desks[1].screen.work = Pixels::new(1920, 0, 0, 1080);
    bench.change(desks.clone());
    bench.does(|desktop, cx| {
        let mut sun = kind("sun", Standing::Ready);
        sun.sizes = vec![WidgetSize::W, WidgetSize::S];
        desktop.set_kinds(vec![sun], cx);
        desktop.set(on(), Cards::default(), cx);
        desktop.add("@a/daily", "sun", None, cx);
    });
    bench.change(desks.clone());
    bench.change(Vec::new());
    assert_eq!(bench.windows(), 0);
    assert_eq!(bench.stored("1"), (String::new(), Frame::default()));
    assert!(take_changes(&bench).is_empty());

    desks[1].screen.work = Pixels::new(1984, 24, 183, 135);
    bench.change(desks.clone());
    bench.change(desks);
    assert_eq!(bench.at("1"), Some(Pixels::new(1984, 24, 183, 135)));
    let wide = Frame::new(0.0, 0.0, 480.0, 160.0);
    let mut expected = cards(&[("side", wide)]);
    expected.items[0].home.key = "1920,0:1920x1080".into();
    assert_eq!(take_changes(&bench), [expected]);
    bench.does(|desktop, _| assert_eq!(desktop.showing[0].widget_size, WidgetSize::S));

    bench.change(two());
    assert_eq!(bench.at("1"), Some(Pixels::new(1936, 16, 480, 160)));
    assert_eq!(bench.stored("1"), ("side".to_owned(), wide));
    bench.does(|desktop, _| assert_eq!(desktop.showing[0].widget_size, WidgetSize::W));
    assert!(take_changes(&bench).is_empty());
}

#[gpui::test]
fn reopening_with_two_new_cards_waits_for_current_screens_and_saves_together(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| cx.set_quit_mode(gpui::QuitMode::Explicit));
    let mut bench = bench(cx);
    bench.put(&[("main", frame(16.0, 16.0))]);
    bench.does(|desktop, cx| desktop.set(DesktopSettings::default(), Cards::default(), cx));
    bench.change(Vec::new());
    bench.does(|desktop, cx| {
        desktop.set(on(), Cards::default(), cx);
        desktop.add("@a/daily", "sun", None, cx);
        desktop.add("@a/daily", "sun", None, cx);
    });
    assert!(take_changes(&bench).is_empty());
    assert_eq!(bench.stored("1").1, Frame::default());
    assert_eq!(bench.stored("2").1, Frame::default());
    bench.change(two());
    assert_eq!(bench.at("1"), Some(Pixels::new(1392, 48, 480, 264)));
    assert_eq!(bench.at("2"), Some(Pixels::new(1392, 336, 480, 264)));
    let mut expected = cards(&[("main", frame(928.0, 32.0)), ("main", frame(928.0, 224.0))]);
    for card in &mut expected.items {
        card.home.key = "0,0:1920x1080".into();
    }
    assert_eq!(take_changes(&bench), [expected]);
}

#[gpui::test]
fn moving_beside_the_dock_keeps_the_wide_copy_until_a_size_is_picked(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut main = desk("main", Pixels::new(0, 0, 544, 768), 2.0, true);
    main.screen.work = Pixels::new(0, 24, 544, 700);
    let mut dock = main.clone();
    dock.screen.work = Pixels::new(85, 24, 459, 700);
    let wide = Frame::new(32.0, 32.0, 480.0, 160.0);
    let other = Frame::new(48.0, 400.0, 208.0, 144.0);
    let mut expected = cards(&[("main", wide), ("main", other)]);
    expected.items[0].revision = 7;
    expected.items[0]
        .settings
        .insert("city".into(), Setting::Text("Paris".into()));
    expected.items[1].click_through = true;
    bench.change(vec![main.clone()]);
    bench.does(|desktop, cx| {
        desktop.eyes.points = true;
        desktop.set(on(), expected.clone(), cx);
    });
    assert_eq!(bench.at("1"), Some(Pixels::new(32, 56, 480, 160)));
    bench.change(vec![dock.clone()]);
    assert_eq!(bench.at("1"), Some(Pixels::new(85, 56, 459, 160)));
    assert!(take_changes(&bench).is_empty());
    bench.drag("1", Act::Move, (105, 76), (105, 236));
    assert_eq!(bench.stored("1").1, wide);
    bench.does(Desktop::drop_it);
    expected.items[0].home.key = "0,0:544x768".into();
    expected.items[0].frame = wide.at(0.0, 192.0);
    assert_eq!(take_changes(&bench), [expected.clone()]);
    assert_eq!(bench.at("1"), Some(Pixels::new(85, 216, 459, 160)));
    bench.change(vec![main.clone()]);
    assert_eq!(bench.at("1"), Some(Pixels::new(16, 216, 480, 160)));
    assert_eq!(bench.stored("2").1, other);
    bench.change(vec![dock]);
    bench.does(|desktop, cx| {
        desktop.rows("1", Lang::Zh);
        assert!(desktop.picked("desktop|1|size|s", cx));
    });
    expected.items[0].frame = Frame::new(16.0, 192.0, 208.0, 144.0);
    assert_eq!(take_changes(&bench), [expected]);
    assert_eq!(bench.at("1"), Some(Pixels::new(101, 216, 208, 144)));
    bench.change(vec![main]);
    assert_eq!(bench.at("1"), Some(Pixels::new(16, 216, 208, 144)));
    assert!(take_changes(&bench).is_empty());
}

fn narrow_left() -> Desk {
    let mut left = desk("left", Pixels::new(-1600, -100, 1600, 1000), 1.25, true);
    left.screen.work = Pixels::new(-1600, -100, 301, 800);
    left
}

#[gpui::test]
fn a_drop_between_scales_checks_the_restored_width_before_changing_home(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let left = narrow_left();
    let mut right = desk("right", Pixels::new(0, 0, 1920, 1080), 1.5, false);
    right.screen.work = Pixels::new(0, 0, 960, 264);
    bench.change(vec![left.clone(), right.clone()]);
    let original = frame(32.0, 32.0);
    let resident = frame(16.0, 0.0);
    bench.put(&[("away", original), ("right", resident)]);
    let start = Pixels::new(-1600, -60, 301, 220);
    assert_eq!(bench.at("1"), Some(start));
    bench.drag("1", Act::Move, (-1580, -40), (552, 24));
    bench.does(Desktop::drop_it);
    assert_eq!(bench.at("1"), Some(start));
    assert_eq!(bench.stored("1"), ("away".to_owned(), original));
    assert!(take_changes(&bench).is_empty());

    right.screen.work = Pixels::new(0, 0, 1080, 264);
    bench.change(vec![left, right]);
    bench.drag("1", Act::Move, (-1580, -40), (552, 24));
    let target = Pixels::new(528, 0, 480, 264);
    assert_eq!(bench.at("1"), Some(target));
    assert_eq!(bench.stored("1"), ("away".to_owned(), original));
    bench.does(|desktop, cx| {
        desktop.look(cx);
        desktop.drop_it(cx);
    });
    assert_eq!(bench.at("1"), Some(target));
    let mut expected = cards(&[("right", frame(352.0, 0.0)), ("right", resident)]);
    expected.items[0].home.key = "0,0:1920x1080".into();
    assert_eq!(take_changes(&bench), [expected]);
}

#[gpui::test]
fn moving_a_guest_on_a_short_screen_changes_its_home_but_keeps_its_custom_height(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    let mut left = narrow_left();
    left.screen.work = Pixels::new(-1600, -70, 1500, 151);
    let right = desk("right", Pixels::new(0, 0, 1920, 1080), 1.5, false);
    let original = Frame::new(64.0, 64.0, 400.0, 304.0);
    bench.change(vec![left.clone(), right.clone()]);
    bench.put(&[("right", original)]);
    bench.change(vec![left.clone()]);
    assert_eq!(bench.at("1"), Some(Pixels::new(-1520, -70, 500, 151)));
    bench.drag("1", Act::Move, (-1500, -50), (-1180, -20));
    let visible = Pixels::new(-1200, -70, 500, 151);
    assert_eq!(bench.at("1"), Some(visible));
    assert_eq!(bench.stored("1"), ("right".to_owned(), original));
    bench.does(Desktop::drop_it);
    assert_eq!(bench.at("1"), Some(visible));
    let saved = original.at(320.0, 0.0);
    assert_eq!(bench.stored("1"), ("left".to_owned(), saved));
    assert_eq!(take_changes(&bench).len(), 1);
    left.screen.work = left.screen.area;
    bench.change(vec![left, right]);
    assert_eq!(bench.at("1"), Some(Pixels::new(-1200, -80, 500, 380)));
    assert_eq!(bench.stored("1"), ("left".to_owned(), saved));
    assert!(take_changes(&bench).is_empty());
}

#[gpui::test]
fn pulling_only_the_bottom_does_not_save_the_temporary_width(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut left = narrow_left();
    bench.change(vec![left.clone()]);
    let original = Frame::new(32.0, 32.0, 464.0, 176.0);
    bench.put(&[("left", original)]);
    let grip = Grip {
        across: None,
        down: Some(Side::End),
    };
    bench.drag("1", Act::Resize(grip), (-1500, 160), (-1500, 280));
    bench.does(Desktop::drop_it);
    assert_eq!(bench.at("1"), Some(Pixels::new(-1600, -60, 301, 340)));
    assert_eq!(bench.stored("1").1, Frame::new(0.0, 32.0, 464.0, 272.0));
    assert_eq!(take_changes(&bench).len(), 1);
    left.screen.work = left.screen.area;
    bench.change(vec![left]);
    assert_eq!(bench.at("1"), Some(Pixels::new(-1580, -60, 580, 340)));
    assert!(take_changes(&bench).is_empty());
}

#[gpui::test]
fn a_guest_keeps_its_original_home_after_clicks_cancelled_drags_and_unplugging(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    let left = narrow_left();
    let right = desk("right", Pixels::new(0, 0, 1920, 1080), 1.0, false);
    let original = Frame::new(64.0, 32.0, 480.0, 160.0);
    bench.change(vec![left.clone(), right.clone()]);
    bench.put(&[("right", original)]);
    bench.change(vec![left.clone()]);
    let start = (-1580, -40);
    bench.drag("1", Act::Move, start, start);
    bench.does(Desktop::drop_it);
    bench.drag("1", Act::Move, start, (-1520, -40));
    bench.does(Desktop::drop_it);
    bench.drag("1", Act::Move, start, (-1580, 240));
    bench.cursor.set(Point {
        x: start.0,
        y: start.1,
    });
    bench.does(Desktop::carry);
    bench.does(Desktop::drop_it);
    assert_eq!(bench.stored("1"), ("right".to_owned(), original));
    bench.change(vec![left.clone(), right.clone()]);
    let restored = Pixels::new(64, 32, 480, 160);
    assert_eq!(bench.at("1"), Some(restored));
    bench.drag("1", Act::Move, (84, 52), (-1580, 240));
    bench.change(vec![right.clone()]);
    bench.does(Desktop::drop_it);
    assert_eq!(bench.at("1"), Some(restored));
    bench.change(vec![left, right.clone()]);
    bench.drag("1", Act::Move, (84, 52), (-1580, 240));
    *bench.desks.lock().unwrap() = vec![right];
    bench.does(|desktop, cx| {
        desktop.look(cx);
        desktop.drop_it(cx);
    });
    assert_eq!(bench.at("1"), Some(restored));
    assert_eq!(bench.stored("1"), ("right".to_owned(), original));
    assert!(take_changes(&bench).is_empty());
}

use super::{Frame, Rect, frame, screen, two};
use crate::{
    board::{layout::Setting, size::WidgetSize},
    desktop::{
        cards::Cards,
        edit::merge,
        ground::Home,
        plan::{place_new, plan},
        settings::{DesktopSettings, Saved},
    },
};

fn waiting(home: Home) -> Cards {
    let mut cards = Cards::default();
    cards.add("p", "w", home, Frame::default()).unwrap();
    cards
}

#[test]
fn a_new_card_prefers_its_home_then_the_cursor_then_the_primary() {
    let grounds = two();
    let left = frame(1568.0, 32.0, 320.0, 176.0);
    let main = frame(2208.0, 32.0, 320.0, 176.0);
    for (home, cursor, at, expected) in [
        (grounds[0].home(), Some((100, 50)), 0_usize, left),
        (Home::default(), Some((-100, 50)), 0, left),
        (Home::default(), None, 1, main),
    ] {
        let mut cards = waiting(home);
        assert!(place_new(&mut cards, &grounds, "1", WidgetSize::M, cursor));
        assert_eq!(cards.items[0].home, grounds[at].home());
        assert_eq!(cards.items[0].frame, expected);
        let shown = &plan(&cards, &grounds)[0];
        assert_eq!((shown.ground, shown.frame), (at, expected));
        assert!(!place_new(&mut cards, &grounds, "1", WidgetSize::S, None));
        assert_eq!(cards.items[0].frame, expected);
    }
}

#[test]
fn a_bad_home_and_pointer_wait_for_a_usable_screen_without_changing_its_index() {
    let [mut left, mut main] = two();
    let original = waiting(main.home());
    let mut cards = original.clone();
    let cursor = Some((12, 12));
    assert!(!place_new(&mut cards, &[], "1", WidgetSize::S, cursor));
    left.work.width = 0;
    for unit in [0.0, -1.0, f64::INFINITY, f64::NAN] {
        main.unit = unit;
        let grounds = [main.clone(), left.clone()];
        assert!(!place_new(&mut cards, &grounds, "1", WidgetSize::S, cursor));
        assert_eq!(cards, original);
        assert!(plan(&cards, &grounds).is_empty());
    }
    main.unit = 1.5;
    main.work.height = 0;
    left.work.width = 1920;
    let grounds = [main, left];
    assert!(place_new(&mut cards, &grounds, "1", WidgetSize::S, cursor));
    assert_eq!(cards.items[0].home, grounds[1].home());
    let expected = frame(1680.0, 32.0, 208.0, 144.0);
    assert_eq!(cards.items[0].frame, expected);
    let shown = &plan(&cards, &grounds)[0];
    assert_eq!((shown.ground, shown.frame), (1, expected));
    assert_eq!(grounds[1].pixels(&shown.frame), Rect::new(-240, 32, 208, 144));
}

#[test]
fn even_a_full_tiny_canvas_only_limits_the_display_of_a_new_copy() {
    let mut small = screen("main", Rect::new(0, 0, 800, 600), 1.0, true);
    small.work = Rect::new(60, 24, 20, 12);
    let mut cards = waiting(small.home());
    cards.add("p", "w", small.home(), Frame::default()).unwrap();
    let grounds = [small];
    assert!(place_new(&mut cards, &grounds, "1", WidgetSize::S, None));
    assert!(place_new(&mut cards, &grounds, "2", WidgetSize::M, None));
    let shown = plan(&cards, &grounds);
    assert_eq!(shown.len(), 2);
    for spot in shown {
        assert_eq!(spot.frame, frame(0.0, 0.0, 20.0, 12.0));
        assert_eq!(grounds[0].pixels(&spot.frame), grounds[0].work);
    }
    assert_eq!(cards.items[0].frame, frame(0.0, 0.0, 208.0, 144.0));
    assert_eq!(cards.items[1].frame, frame(0.0, 0.0, 320.0, 176.0));
}

#[test]
fn two_copies_keep_their_sizes_through_merge_reload_and_a_larger_work_area() {
    let full = screen("left", Rect::new(-1600, -240, 1600, 1000), 1.25, true);
    let mut small = full.clone();
    small.work = Rect::new(-1580, -210, 301, 800);
    let grounds = [small];
    let mut original = Saved {
        settings: DesktopSettings {
            on: true,
            locked: true,
        },
        cards: waiting(full.home()),
    };
    original
        .cards
        .add("p", "w", full.home(), Frame::default())
        .unwrap();
    let mut proposed = original.clone();
    let cards = &mut proposed.cards;
    assert!(place_new(cards, &grounds, "1", WidgetSize::W, None));
    assert!(place_new(cards, &grounds, "2", WidgetSize::L, None));
    assert_eq!(cards.items[0].frame, frame(0.0, 32.0, 480.0, 160.0));
    assert_eq!(cards.items[1].frame, frame(0.0, 208.0, 320.0, 272.0));
    let shown = plan(cards, &grounds);
    assert_eq!(
        grounds[0].pixels(&shown[0].frame),
        Rect::new(-1580, -170, 301, 200)
    );
    assert_eq!(
        grounds[0].pixels(&shown[1].frame),
        Rect::new(-1580, 50, 301, 340)
    );

    let mut latest = original.clone();
    let other = &mut latest.cards.items[1];
    other.click_through = true;
    other
        .settings
        .insert("city".into(), Setting::Text("Paris".into()));
    other.revision = 7;
    let merged = merge(&original, &latest, &proposed).unwrap();
    assert!(!merged.conflict);
    let json = serde_json::to_string(&merged.desktop).unwrap();
    let reopened = serde_json::from_str::<Saved>(&json).unwrap().cleaned();
    latest.cards.items[0].frame = frame(0.0, 32.0, 480.0, 160.0);
    latest.cards.items[1].frame = frame(0.0, 208.0, 320.0, 272.0);
    assert_eq!(reopened, latest);
    assert_eq!(plan(&reopened.cards, &grounds), shown);
    let restored = plan(&reopened.cards, &[full]);
    assert_eq!(restored[0].frame, frame(16.0, 32.0, 480.0, 160.0));
    assert_eq!(restored[1].frame, frame(16.0, 208.0, 320.0, 272.0));
}

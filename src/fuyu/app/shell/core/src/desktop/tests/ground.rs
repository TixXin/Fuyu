use super::{frame, screen, two};
use crate::{
    desktop::{
        cards::Cards,
        ground::{Ground, Home, own, under},
        plan::plan,
    },
    place::Rect,
};

fn home(id: &str, key: &str) -> Home {
    Home {
        id: id.to_owned(),
        key: key.to_owned(),
    }
}

#[test]
fn a_screen_is_known_by_its_name_then_its_place_then_its_corner() {
    let two = two();
    assert_eq!(own(&home("main", "9,9:1x1"), &two), Some(1));
    assert_eq!(own(&home("", "-1920,0:1920x1080"), &two), Some(0));
    assert_eq!(own(&home("", "0,0:1920x1080"), &two), Some(1));
    assert_eq!(own(&home("gone", "5000,0:1920x1080"), &two), None);
    assert_eq!(own(&Home::default(), &two), None);
}

#[test]
fn the_same_card_has_the_right_pixels_on_screens_of_any_scale() {
    let [left, main] = two();
    let card = frame(16.0, 32.0, 320.0, 176.0);
    assert_eq!(left.pixels(&card), Rect::new(-1904, 32, 320, 176));
    assert_eq!(main.pixels(&card), Rect::new(24, 48, 480, 264));
    assert_eq!(main.point(24, 48), (16.0, 32.0));
    assert_eq!(under(&[left, main], -4, 500), Some(0));
}

#[test]
fn cards_of_an_unplugged_screen_wait_on_the_main_one_and_go_back() {
    let two = two();
    let mut cards = Cards::default();
    let spot = frame(16.0, 16.0, 208.0, 144.0);
    cards.add("p", "away", two[0].home(), spot);
    cards.add("p", "here", two[1].home(), spot);
    let both = plan(&cards, &two);
    assert_eq!(
        both.iter().map(|spot| spot.ground).collect::<Vec<_>>(),
        [0, 1]
    );
    assert!(both.iter().all(|one| one.frame == spot));
    let alone = plan(&cards, &two[1..]);
    let find = |id: &str| alone.iter().find(|spot| spot.id == id).unwrap().frame;
    assert_eq!(find("2"), spot);
    assert!(!find("1").meets(&spot, 0.0));
    assert_eq!(cards.get("1").unwrap().frame, spot);
    assert_eq!(plan(&cards, &two), both);
    assert!(plan(&cards, &[]).is_empty());
}

#[test]
fn a_screen_with_another_resolution_keeps_its_cards_inside() {
    let small = [screen("main", Rect::new(0, 0, 1280, 720), 1.0, true)];
    let mut cards = Cards::default();
    cards.add(
        "p",
        "w",
        small[0].home(),
        frame(2000.0, 1200.0, 208.0, 144.0),
    );
    let spot = &plan(&cards, &small)[0];
    assert!(spot.frame.right() <= 1264.0 && spot.frame.bottom() <= 656.0);
}

#[test]
fn empty_ids_never_match_nameless_screens_and_under_skips_unusable_screens() {
    let nameless = screen("", Rect::new(0, 0, 1920, 1080), 1.0, true);
    let second = screen("ext", Rect::new(1920, 0, 1920, 1080), 1.0, false);
    let grounds = [nameless.clone(), second.clone()];
    assert_eq!(own(&Home::default(), &grounds), None);
    assert_eq!(own(&home("", &second.key()), &grounds), Some(1));

    let asleep = Ground {
        id: "sleep".into(),
        area: Rect::new(1920, 0, 1920, 1080),
        work: Rect::new(1920, 0, 0, 0),
        unit: 1.0,
        primary: false,
    };
    assert_eq!(under(&[nameless, asleep], 2_000, 500), Some(0));
}

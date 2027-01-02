use crate::wing::{Opens, Reveals, Rules, View, Wing, WingEdge, WingSettings};

fn rules(change: impl FnOnce(&mut WingSettings)) -> Rules {
    let mut settings = WingSettings::default();
    change(&mut settings);
    Rules::new(&settings, WingEdge::Left, 3)
}

fn opened(rules: &Rules) -> Wing {
    let mut wing = Wing::default();
    wing.pointer(true, 0.0, rules);
    wing.tick(200.0, false, rules);
    assert!(wing.is_open());
    wing
}

#[test]
fn resting_on_the_handle_opens_it_and_passing_over_does_not() {
    let rules = rules(|_| {});
    let mut wing = Wing::default();
    wing.pointer(true, 0.0, &rules);
    wing.tick(199.0, false, &rules);
    assert_eq!(wing.view(), View::Handle);
    wing.pointer(false, 199.0, &rules);
    wing.tick(400.0, false, &rules);
    assert_eq!((wing.view(), wing.due()), (View::Handle, None));
    wing.pointer(true, 500.0, &rules);
    wing.tick(700.0, false, &rules);
    assert_eq!(wing.view(), View::Drawer);
}

#[test]
fn it_goes_back_a_moment_after_the_pointer_left_and_not_if_it_returns() {
    let rules = rules(|_| {});
    let mut wing = opened(&rules);
    wing.pointer(false, 1_000.0, &rules);
    wing.pointer(true, 1_300.0, &rules);
    wing.tick(1_400.0, false, &rules);
    assert!(wing.is_open());
    wing.pointer(false, 2_000.0, &rules);
    wing.tick(2_359.0, false, &rules);
    assert!(wing.is_open());
    wing.tick(2_360.0, false, &rules);
    assert!(!wing.is_open());
}

#[test]
fn it_waits_for_someone_typing_and_then_goes() {
    let rules = rules(|_| {});
    let mut wing = opened(&rules);
    wing.pointer(false, 1_000.0, &rules);
    wing.tick(1_360.0, true, &rules);
    assert!(wing.is_open());
    wing.tick(1_720.0, false, &rules);
    assert!(!wing.is_open());
}

#[test]
fn a_pinned_wing_opens_by_itself_and_stays_until_it_is_unpinned() {
    let pinned = rules(|settings| settings.left.pinned = true);
    let mut wing = Wing::default();
    wing.settle(0.0, &pinned);
    assert_eq!(wing.view(), View::Drawer);
    wing.pointer(true, 10.0, &pinned);
    wing.pointer(false, 20.0, &pinned);
    assert_eq!(wing.due(), None);
    let loose = rules(|_| {});
    wing.settle(1_000.0, &loose);
    wing.tick(1_360.0, false, &loose);
    assert!(!wing.is_open());
}

#[test]
fn closing_it_under_the_pointer_does_not_open_it_again_at_once() {
    let rules = rules(|_| {});
    let mut wing = opened(&rules);
    wing.close();
    wing.pointer(true, 300.0, &rules);
    assert_eq!(wing.due(), None);
    wing.pointer(false, 400.0, &rules);
    wing.pointer(true, 500.0, &rules);
    assert_eq!(wing.due(), Some(700.0));
}

#[test]
fn opened_by_a_click_it_ignores_the_pointer_and_goes_with_the_keyboard() {
    let rules = rules(|settings| settings.opens = Opens::Click);
    let mut wing = Wing::default();
    wing.pointer(true, 0.0, &rules);
    assert_eq!(wing.due(), None);
    wing.press(&rules);
    assert_eq!(wing.view(), View::Drawer);
    wing.pointer(false, 10.0, &rules);
    assert_eq!(wing.due(), None);
    wing.lost_keyboard(&rules);
    assert!(!wing.is_open());
}

#[test]
fn the_strip_comes_first_only_when_asked_and_when_there_is_one() {
    let first = |reveals, count| {
        let settings = WingSettings {
            reveals,
            ..WingSettings::default()
        };
        let mut wing = Wing::default();
        wing.press(&Rules::new(&settings, WingEdge::Left, count));
        wing.view()
    };
    assert_eq!(first(Reveals::Auto, 3), View::Drawer);
    assert_eq!(first(Reveals::Click, 3), View::Strip);
    assert_eq!(first(Reveals::HoverItem, 3), View::Strip);
    assert_eq!(first(Reveals::Click, 0), View::Drawer);
}

#[test]
fn resting_on_an_item_shows_its_page_only_with_that_setting() {
    let resting = rules(|settings| settings.reveals = Reveals::HoverItem);
    let mut wing = opened(&resting);
    wing.over_item(Some("todo"), 1_000.0, &resting);
    assert_eq!(wing.tick(1_064.0, false, &resting), None);
    assert_eq!(wing.tick(1_065.0, false, &resting).as_deref(), Some("todo"));
    assert_eq!(wing.view(), View::Drawer);
    let clicking = rules(|settings| settings.reveals = Reveals::Click);
    let mut wing = opened(&clicking);
    wing.over_item(Some("todo"), 1_000.0, &clicking);
    assert_eq!(wing.due(), None);
}

#[test]
fn leaving_the_strip_keeps_the_leave_timer_even_if_item_hover_fires_afterward() {
    let resting = rules(|settings| settings.reveals = Reveals::HoverItem);
    let mut wing = opened(&resting);
    wing.over_item(Some("todo"), 1_000.0, &resting);
    wing.pointer(false, 1_010.0, &resting);
    let leave_at = wing.due();
    assert_eq!(leave_at, Some(1_370.0));
    wing.over_item(None, 1_020.0, &resting);
    assert_eq!(wing.due(), leave_at);
    wing.over_item(Some("todo"), 1_030.0, &resting);
    assert_eq!(wing.due(), leave_at);
    assert_eq!(wing.tick(1_370.0, false, &resting), None);
    assert!(!wing.is_open());

    let pinned = rules(|settings| {
        settings.reveals = Reveals::HoverItem;
        settings.left.pinned = true;
    });
    let mut wing = Wing::default();
    wing.settle(0.0, &pinned);
    wing.over_item(Some("todo"), 1_000.0, &pinned);
    wing.settle(1_010.0, &pinned);
    assert_eq!(wing.tick(1_065.0, false, &pinned).as_deref(), Some("todo"));

    wing.over_item(Some("next"), 2_000.0, &pinned);
    wing.settle(2_010.0, &resting);
    assert_eq!(wing.due(), Some(2_370.0));
    assert_eq!(wing.tick(2_370.0, false, &resting), None);
    assert!(!wing.is_open());
}

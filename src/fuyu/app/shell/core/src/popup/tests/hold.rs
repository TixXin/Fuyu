use crate::popup::*;

const NOTEPAD: Option<isize> = Some(7);
const EXPLORER: isize = 9;

fn now(front: Front, window: Option<isize>) -> Now {
    Now {
        front,
        window,
        ..Now::default()
    }
}

#[test]
fn it_leaves_the_keyboard_alone_for_the_start_menu_and_for_a_rename() {
    assert_eq!(opens_with(Front::Plain, NOTEPAD), Hold::Keyboard);
    assert_eq!(opens_with(Front::Plain, None), Hold::Keyboard);
    assert_eq!(opens_with(Front::Flyout, Some(3)), Hold::BesideFlyout);
    assert_eq!(
        opens_with(Front::Renaming, Some(EXPLORER)),
        Hold::WhileRenaming { window: EXPLORER }
    );
}

#[test]
fn the_shortcut_opens_closes_and_takes_the_keyboard_from_the_start_menu() {
    let again = |hold| pressed(Some(hold), Front::Plain, NOTEPAD);
    assert_eq!(
        pressed(None, Front::Plain, NOTEPAD),
        Press::Open(Hold::Keyboard)
    );
    assert_eq!(again(Hold::BesideFlyout), Press::TakeKeyboard);
    assert_eq!(
        again(Hold::WhileRenaming { window: EXPLORER }),
        Press::Close
    );
    assert_eq!(again(Hold::Keyboard), Press::Close);
    assert_eq!(again(Hold::Without { window: NOTEPAD }), Press::Close);
}

#[test]
fn going_to_another_window_closes_it_unless_pinned_or_capturing() {
    let elsewhere = now(Front::Plain, NOTEPAD);
    assert!(!stays(Hold::Keyboard, elsewhere));
    let ours = Now {
        ours: true,
        ..elsewhere
    };
    let pinned = Now {
        pinned: true,
        ..elsewhere
    };
    let capturing = Now {
        capturing: true,
        ..elsewhere
    };
    assert!(
        [ours, pinned, capturing]
            .into_iter()
            .all(|now| stays(Hold::Keyboard, now))
    );
}

#[test]
fn without_the_keyboard_it_lasts_as_long_as_what_it_was_opened_over() {
    let rename = Hold::WhileRenaming { window: EXPLORER };
    assert!(stays(Hold::BesideFlyout, now(Front::Flyout, Some(4))));
    assert!(!stays(Hold::BesideFlyout, now(Front::Plain, NOTEPAD)));
    assert!(stays(rename, now(Front::Renaming, Some(EXPLORER))));
    assert!(!stays(rename, now(Front::Plain, Some(EXPLORER))));
    assert!(!stays(rename, now(Front::Renaming, Some(EXPLORER + 1))));
}

#[test]
fn a_refused_keyboard_does_not_close_it_until_the_front_changes() {
    let refused = Hold::Without { window: NOTEPAD };
    assert!(stays(refused, now(Front::Plain, NOTEPAD)));
    assert!(!stays(refused, now(Front::Plain, Some(8))));
}

#[test]
fn it_watches_the_front_only_while_losing_it_could_close_it() {
    let without = Hold::Without { window: NOTEPAD };
    assert!(looks_again(Hold::BesideFlyout, false));
    assert!(looks_again(Hold::WhileRenaming { window: EXPLORER }, false));
    assert!(looks_again(without, false));
    assert!(!looks_again(Hold::Keyboard, false));
    assert!(!looks_again(without, true));
}

#[test]
fn it_is_back_only_when_the_window_it_covered_is_in_front() {
    let mut way = WayBack::new(true, Some(1), NOTEPAD);
    assert_eq!(way.look(Some(1)), None);
    assert_eq!(way.look(Some(EXPLORER)), None);
    assert_eq!(way.look(NOTEPAD), Some(Ok(())));
    let mut beside = WayBack::new(false, Some(EXPLORER), NOTEPAD);
    assert_eq!(beside.look(Some(EXPLORER)), Some(Ok(())));
}

#[test]
fn it_says_why_it_did_not_get_back() {
    let mut alone = WayBack::new(true, Some(1), None);
    assert_eq!(alone.look(Some(1)), Some(Err(NotBack::Gone)));
    let mut stuck = WayBack::new(true, Some(1), NOTEPAD);
    let answer = (0..50).find_map(|_| stuck.look(Some(EXPLORER)));
    assert_eq!(answer, Some(Err(NotBack::Refused)));
}

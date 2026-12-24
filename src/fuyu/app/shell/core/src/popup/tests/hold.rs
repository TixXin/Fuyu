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
fn only_what_the_system_does_not_announce_is_looked_at_again() {
    assert!(looks_again(Hold::BesideFlyout));
    assert!(looks_again(Hold::WhileRenaming { window: EXPLORER }));
    assert!(!looks_again(Hold::Keyboard));
    assert!(!looks_again(Hold::Without { window: NOTEPAD }));
}

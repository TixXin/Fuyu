use crate::tray::{Click, Reopened, clicked, icon_shown, reopened};

#[test]
fn a_hidden_icon_comes_back_while_the_island_is_off() {
    assert!(icon_shown(false, false));
    assert!(!icon_shown(false, true));
    assert!(icon_shown(true, true) && icon_shown(true, false));
}

#[test]
fn opening_fuyu_again_always_leads_somewhere() {
    let went = |shows_island, opens_settings| Reopened {
        shows_island,
        opens_settings,
    };
    assert_eq!(reopened(true, true), went(true, false));
    assert_eq!(reopened(false, true), went(true, true));
    assert_eq!(reopened(true, false), went(false, true));
    assert_eq!(reopened(false, false), went(false, true));
}

#[test]
fn the_click_that_closed_the_card_does_not_open_it_again() {
    assert_eq!(clicked(false, None, true), Click::Open);
    assert_eq!(clicked(true, None, true), Click::Close);
    assert_eq!(clicked(false, Some(120.0), true), Click::Nothing);
    assert_eq!(clicked(false, Some(400.0), true), Click::Open);
}

#[test]
fn the_menu_steps_in_when_nothing_can_be_drawn() {
    assert_eq!(clicked(false, None, false), Click::Menu);
    assert_eq!(clicked(true, None, false), Click::Close);
}

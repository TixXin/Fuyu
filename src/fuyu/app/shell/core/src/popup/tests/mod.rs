mod hold;
mod place;
mod side_view;

use super::{Anchor, Refusal, Spot, admit};
use crate::place::Rect;

#[test]
fn the_eighth_window_and_the_last_global_slot_are_usable() {
    let open = |mine, others| {
        let owned = std::iter::repeat_n((true, false), mine);
        let rest = std::iter::repeat_n((false, false), others);
        admit(owned.chain(rest), false, true, true)
    };
    assert_eq!(open(7, 16), Ok(()));
    assert_eq!(open(8, 0), Err(Refusal::PluginLimit));
    assert_eq!(open(2, 22), Err(Refusal::TotalLimit));
}

#[test]
fn a_strip_requires_platform_support_the_users_choice_and_an_empty_slot() {
    assert_eq!(admit([].into_iter(), true, false, true), Err(Refusal::Unsupported));
    assert_eq!(admit([].into_iter(), true, true, false), Err(Refusal::TaskbarBusy));
    for mine in [true, false] {
        let taken = [(mine, true)];
        assert_eq!(admit(taken.into_iter(), true, true, true), Err(Refusal::TaskbarBusy));
        assert_eq!(admit(taken.into_iter(), false, true, true), Ok(()));
    }
}

#[test]
fn a_large_window_from_a_removed_display_fits_the_remaining_work_area() {
    let work = Rect::new(-1200, 0, 1200, 800);
    let spot = Spot { work, scale: 1.5, pointer: None, flyout: None };
    assert_eq!(super::place(Anchor::At((3200, 100)), (1400.0, 900.0), spot), work);
}

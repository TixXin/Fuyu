use super::{IslandNow::{Behind, Hidden, Off, Shown}, icon_shown, island_on};

#[test]
fn a_temporary_island_keeps_the_fallback_icon_until_the_island_is_enabled() {
    for (off, shown, attached, fallback) in [
        (true, Off, false, true),
        (true, Shown, false, true),
        (true, Shown, true, true),
        (true, Behind, true, true),
        (false, Shown, true, false),
        (false, Behind, true, false),
        (true, Off, true, true),
    ] {
        let on = island_on(off, shown, attached);
        assert_eq!(icon_shown(false, on), fallback, "{off} {shown:?} {attached}");
        assert!(icon_shown(true, on));
    }
}

#[test]
fn a_hidden_island_can_lose_its_window_and_show_again_before_reattaching() {
    assert!(island_on(false, Hidden, true));
    assert!(!island_on(false, Hidden, false));
    assert!(island_on(false, Shown, false));
    assert!(island_on(false, Shown, true));
}

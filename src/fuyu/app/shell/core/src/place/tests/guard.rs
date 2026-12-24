use super::super::guard::Push;

fn flush() -> Push {
    Push {
        current_top: 0,
        screen_top: 0,
        work_top: 48,
        under_menu_bar: false,
        dragging: false,
        top_anchored: true,
        intended: Some((553, 0)),
        next: (553, 48),
    }
}

#[test]
fn external_push_below_top_bar_is_blocked_for_flush_and_tucked_island() {
    assert!(flush().is_blocked());
    assert!(
        Push {
            current_top: -76,
            intended: Some((553, -76)),
            next: (553, 48),
            ..flush()
        }
        .is_blocked()
    );
}

#[test]
fn internal_slides_and_explicit_downward_moves_are_allowed() {
    assert!(
        !Push {
            current_top: -76,
            intended: Some((553, 0)),
            next: (553, -40),
            ..flush()
        }
        .is_blocked()
    );
    assert!(
        !Push {
            current_top: 0,
            intended: Some((553, 80)),
            next: (553, 80),
            ..flush()
        }
        .is_blocked()
    );
    assert!(
        !Push {
            current_top: 80,
            intended: Some((553, 0)),
            next: (553, 50),
            ..flush()
        }
        .is_blocked()
    );
}

#[test]
fn dragging_under_menu_bar_non_top_or_flat_work_area_are_not_blocked() {
    assert!(
        !Push {
            dragging: true,
            ..flush()
        }
        .is_blocked()
    );
    assert!(
        !Push {
            under_menu_bar: true,
            ..flush()
        }
        .is_blocked()
    );
    assert!(
        !Push {
            top_anchored: false,
            ..flush()
        }
        .is_blocked()
    );
    assert!(
        !Push {
            work_top: 0,
            ..flush()
        }
        .is_blocked()
    );
    assert!(
        !Push {
            intended: None,
            ..flush()
        }
        .is_blocked()
    );
}

#[test]
fn negative_monitor_coordinates_still_block_top_bar_push() {
    let upper = Push {
        current_top: -1080,
        screen_top: -1080,
        work_top: -1032,
        intended: Some((100, -1080)),
        next: (100, -1032),
        ..flush()
    };
    assert!(upper.is_blocked());
    assert!(
        !Push {
            next: (100, -1100),
            ..upper
        }
        .is_blocked()
    );
}

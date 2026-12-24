use std::collections::BTreeMap;

use super::HOME;
use crate::pages::size::{PageSizes, PanelSize, clean};

const PANEL: PanelSize = size(800.0, 320.0);

const fn size(width: f64, height: f64) -> PanelSize {
    PanelSize { width, height }
}

fn own(sizes: &[(&str, PanelSize)]) -> BTreeMap<String, PanelSize> {
    sizes
        .iter()
        .map(|(page, size)| ((*page).to_owned(), *size))
        .collect()
}

fn sizes(own: &BTreeMap<String, PanelSize>) -> PageSizes<'_> {
    PageSizes {
        panel: PANEL,
        own,
        shared_with: None,
    }
}

#[test]
fn pages_use_the_panel_size_unless_they_declare_a_taller_one() {
    let none = own(&[]);
    assert_eq!(sizes(&none).of("music", None), PANEL);
    assert_eq!(sizes(&none).of("music", Some(320.0)), PANEL);
    let large = PageSizes {
        panel: size(1400.0, 900.0),
        ..sizes(&none)
    };
    assert_eq!(large.by_default(None), size(1400.0, 900.0));
}

#[test]
fn declared_heights_follow_the_panel_slider() {
    let none = own(&[]);
    for height in [427.0, 508.0, 381.0, 395.0, 412.0, 410.0, 382.0] {
        assert_eq!(sizes(&none).of("page", Some(height)), size(800.0, height));
    }
    let taller = PageSizes {
        panel: size(920.0, 360.0),
        ..sizes(&none)
    };
    assert_eq!(taller.of("agents", Some(427.0)), size(920.0, 467.0));
    let shorter = PageSizes {
        panel: size(800.0, 240.0),
        ..sizes(&none)
    };
    assert_eq!(shorter.of("todo", Some(381.0)), size(800.0, 301.0));
    assert_eq!(shorter.of("small", Some(200.0)).height, 240.0);
}

#[test]
fn the_home_page_follows_the_panel_both_wider_and_narrower() {
    let none = own(&[]);
    for panel in [size(1400.0, 900.0), size(480.0, 320.0)] {
        let sizes = PageSizes {
            panel,
            ..sizes(&none)
        };
        assert_eq!(sizes.of(HOME, None), panel);
    }
}

#[test]
fn a_size_dragged_on_the_island_wins_over_the_page_default() {
    let dragged = own(&[("todo", size(1000.0, 300.0))]);
    assert_eq!(sizes(&dragged).of("todo", Some(381.0)), size(1000.0, 300.0));
    assert_eq!(
        sizes(&dragged).of("calendar", Some(395.0)),
        size(800.0, 395.0)
    );
}

#[test]
fn the_widest_page_is_the_widest_dragged_size_or_the_panel() {
    let none = own(&[]);
    assert_eq!(sizes(&none).widest(), 800.0);
    let wide = own(&[(HOME, size(820.0, 329.0)), ("todo", size(640.0, 300.0))]);
    assert_eq!(sizes(&wide).widest(), 820.0);
    let narrow = own(&[("todo", size(640.0, 300.0))]);
    assert_eq!(sizes(&narrow).widest(), 800.0);
}

#[test]
fn a_shared_size_is_the_home_size_and_the_pages_keep_their_own_for_later() {
    let saved = own(&[
        (HOME, size(1051.0, 320.0)),
        ("agents", size(680.0, 520.0)),
        ("todo", size(700.0, 360.0)),
    ]);
    let shared = PageSizes {
        shared_with: Some(HOME),
        ..sizes(&saved)
    };
    assert_eq!(shared.key("agents"), HOME);
    assert_eq!(sizes(&saved).key("agents"), "agents");
    assert_eq!(shared.of("agents", Some(427.0)), size(1051.0, 320.0));
    assert_eq!(shared.of("calendar", Some(395.0)), size(1051.0, 320.0));
    assert_eq!(shared.widest(), 1051.0);
    assert_eq!(sizes(&saved).of("agents", None), size(680.0, 520.0));
    let none = own(&[]);
    let unset = PageSizes {
        shared_with: Some(HOME),
        ..sizes(&none)
    };
    assert_eq!(unset.of("agents", Some(427.0)), PANEL);
}

#[test]
fn saved_sizes_are_rounded_and_kept_inside_the_limits() {
    let long = "x".repeat(121);
    let saved = clean(own(&[
        ("todo", size(100.0, 99_999.0)),
        ("music", size(600.4, 300.5)),
        ("broken", size(f64::NAN, 300.0)),
        ("", PANEL),
        (&long, PANEL),
    ]));
    assert_eq!(
        saved,
        own(&[("todo", size(480.0, 4320.0)), ("music", size(600.0, 301.0))])
    );
}

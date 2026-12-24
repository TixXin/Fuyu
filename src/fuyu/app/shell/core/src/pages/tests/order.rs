use super::{HOME, book, every, layout, pages, without};
use crate::pages::{
    book::{Book, Page},
    layout::{Dock, PageLayout, Sides, Step},
};

#[test]
fn an_empty_layout_keeps_the_declared_order() {
    let list = every();
    let empty = PageLayout::default();
    let order = book(&list, &empty).order();
    assert_eq!(
        order,
        list.iter().map(|page| page.id.as_str()).collect::<Vec<_>>()
    );
}

#[test]
fn a_page_without_a_rank_goes_last() {
    let list = [
        Page::new("late", None),
        Page::new("second", 20),
        Page::new("first", 10),
    ];
    let empty = PageLayout::default();
    assert_eq!(book(&list, &empty).order(), ["first", "second", "late"]);
}

#[test]
fn the_header_the_digits_and_cycling_follow_the_users_order_and_skip_hidden_pages() {
    let order = [
        "timer",
        "todo",
        "agents",
        "music",
        "calendar",
        "clipboard",
        "shelf",
        "screenshots",
        "qq",
        "translation",
    ];
    let saved = layout(&order, &["music", "qq"]);
    let list = every();
    let view = book(&list, &saved);
    let shown = [
        "timer",
        "todo",
        "agents",
        "calendar",
        "clipboard",
        "shelf",
        "screenshots",
        "translation",
    ];
    assert_eq!(view.order(), shown);
    assert_eq!(view.header(), shown);
    assert_eq!(view.for_digit(1), Some("timer"));
    assert_eq!(view.for_digit(3), Some("agents"));
    assert_eq!(view.for_digit(0), None);
    assert_eq!(view.for_digit(9), None);
    assert_eq!(view.digit_label("todo", "Alt").as_deref(), Some("Alt+2"));
    assert_eq!(view.digit_label("music", "Alt"), None);
    assert_eq!(view.cycle("translation", Step::Forward), Some("timer"));
    assert_eq!(view.cycle("timer", Step::Back), Some("translation"));
    assert_eq!(view.cycle("music", Step::Forward), Some("timer"));
    assert_eq!(view.cycle("music", Step::Back), Some("translation"));
    assert!(!view.is_shown("music") && !view.is_shown("qq"));
    assert!(view.is_shown("todo"));
    assert_eq!(view.resolve("music"), Some("music"));
    let off = without(every(), &["calendar"]);
    assert!(!book(&off, &saved).is_shown("calendar"));
    let unseen = layout(&["timer", "todo", "music"], &["music"]);
    assert_eq!(book(&list, &unseen).order()[..2], ["agents", "timer"]);
}

#[test]
fn one_page_alone_has_nothing_to_cycle_to() {
    let list = pages(&["todo"]);
    let empty = PageLayout::default();
    let view = book(&list, &empty);
    assert_eq!(view.cycle("todo", Step::Forward), None);
    assert_eq!(view.cycle("gone", Step::Forward), None);
}

#[test]
fn the_header_stays_a_part_of_the_order_when_unseen_pages_anchor_to_disabled_ones() {
    let mut list = without(every(), &["music", "clipboard", "shelf", "screenshots"]);
    for page in &mut list {
        page.in_header = !matches!(page.id.as_str(), "agents" | "qq" | "translation");
    }
    let saved = layout(&["timer", "music", "todo", "agents"], &[]);
    let view = book(&list, &saved);
    assert_eq!(
        view.order(),
        ["timer", "qq", "translation", "calendar", "todo", "agents"]
    );
    assert_eq!(view.header(), ["timer", "calendar", "todo"]);
}

#[test]
fn a_page_moved_to_a_side_leaves_the_header_and_the_digits() {
    let list = pages(&[HOME, "todo", "qq", "translation"]);
    let mut saved = PageLayout::default();
    saved.set_dock("qq", Dock::Left);
    saved.set_dock("translation", Dock::Right);
    let view = Book {
        sides: Sides {
            left: true,
            right: true,
        },
        ..book(&list, &saved)
    };
    assert_eq!(view.header(), [HOME, "todo"]);
    assert_eq!(view.resolve("qq"), Some(HOME));
    assert_eq!(book(&list, &saved).header().len(), 4);
}

#[test]
fn a_page_that_is_gone_falls_back_to_the_first_one_that_can_be_shown() {
    let list = without(pages(&[HOME, "todo", "music"]), &[HOME, "music"]);
    let empty = PageLayout::default();
    let view = book(&list, &empty);
    assert_eq!(view.resolve("music"), Some("todo"));
    assert_eq!(view.resolve("gone"), Some("todo"));
    assert_eq!(book(&[], &empty).resolve("todo"), None);
}

#[test]
fn pages_without_a_rank_stand_in_the_same_order_however_they_load() {
    let mut list = ["c/x", "a/y", "a/x"].map(|id| Page::new(id, None));
    let empty = PageLayout::default();
    assert_eq!(book(&list, &empty).order(), ["a/x", "a/y", "c/x"]);
    list.reverse();
    assert_eq!(book(&list, &empty).order(), ["a/x", "a/y", "c/x"]);
    let own = PageLayout {
        order: ["c/x", "a/x"].map(str::to_owned).to_vec(),
        ..PageLayout::default()
    };
    assert_eq!(book(&list, &own).order()[0], "c/x");
}

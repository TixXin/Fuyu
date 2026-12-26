use super::{ids, layout};
use crate::pages::layout::{Dock, PageLayout, Sides, Step, arrange, clean_name};

#[test]
fn a_saved_layout_drops_repeats_and_blank_ids() {
    let saved = layout(&["timer", "timer", "", "todo"], &["music", ""]);
    assert_eq!(saved.cleaned(), layout(&["timer", "todo"], &["music"]));
    assert_eq!(PageLayout::default().cleaned(), PageLayout::default());
}

#[test]
fn a_page_the_saved_order_has_not_seen_goes_right_after_the_page_before_it() {
    assert_eq!(
        arrange(&["a", "b", "c", "d"], &ids(&["c", "a"])),
        ["c", "d", "a", "b"]
    );
    assert_eq!(
        arrange(&["new", "a", "b"], &ids(&["b", "a"])),
        ["new", "b", "a"]
    );
    assert_eq!(
        arrange(&["a", "b"], &ids(&["gone-plugin", "b", "a"])),
        ["gone-plugin", "b", "a"]
    );
}

#[test]
fn moving_skips_pages_that_are_not_listed_and_hiding_toggles_one_id() {
    let listed = ["agents", "todo", "music"];
    let saved = layout(&["agents", "plugin-gone", "todo", "music"], &[]);
    let mut moved = saved.clone();
    assert!(moved.step(&listed, "todo", Step::Back));
    assert_eq!(moved.order, ["todo", "plugin-gone", "agents", "music"]);
    let mut still = saved.clone();
    assert!(!still.step(&listed, "agents", Step::Back));
    assert!(!still.step(&listed, "music", Step::Forward));
    assert_eq!(still, saved);
    let mut fresh = PageLayout::default();
    assert!(fresh.step(&listed, "music", Step::Back));
    assert_eq!(fresh.order, ["agents", "music", "todo"]);
    let mut hidden = saved;
    hidden.set_hidden("music", true);
    hidden.set_hidden("music", true);
    assert_eq!(hidden.hidden, ["music"]);
    hidden.set_hidden("music", false);
    assert!(hidden.hidden.is_empty());
}

#[test]
fn dragging_a_page_puts_it_before_another_one_or_at_the_end() {
    let listed = ["agents", "todo", "music", "panel"];
    let empty = layout(&[], &["music"]);
    let mut first = empty.clone();
    assert!(first.place(&listed, "panel", Some("agents")));
    assert_eq!(
        first,
        layout(&["panel", "agents", "todo", "music"], &["music"])
    );
    let mut last = empty.clone();
    assert!(last.place(&listed, "agents", None));
    assert_eq!(last.order, ["todo", "music", "panel", "agents"]);
    let mut same = empty.clone();
    assert!(!same.place(&listed, "todo", Some("todo")));
    assert!(!same.place(&listed, "todo", Some("missing")));
    assert_eq!(same, empty);
}

#[test]
fn junk_icons_drop_out() {
    let mut saved = PageLayout::default();
    let long = "x".repeat(41);
    for (id, icon) in [
        ("todo", "star"),
        ("", "cat"),
        ("calendar", ""),
        ("timer", &long),
    ] {
        saved.icons.insert(id.to_owned(), icon.to_owned());
    }
    let cleaned = saved.cleaned();
    assert_eq!(cleaned.icons.len(), 1);
    assert_eq!(cleaned.icon("todo"), Some("star"));
}

#[test]
fn setting_a_page_icon_keeps_the_rest_and_clearing_it_goes_back() {
    let saved = layout(&["timer", "todo"], &["music"]);
    let mut starred = saved.clone();
    starred.set_icon("todo", Some("star"));
    starred.set_icon("todo", Some("cat"));
    assert_eq!(starred.icon("todo"), Some("cat"));
    let mut changed = starred.clone();
    changed.set_hidden("todo", true);
    changed.step(&["timer", "todo"], "todo", Step::Back);
    assert_eq!(changed.icons, starred.icons);
    starred.set_icon("todo", None);
    assert_eq!(starred, saved);
}

#[test]
fn page_names_are_trimmed_and_cut_to_sixteen_characters() {
    let long = "一二三四五六七八九十甲乙丙丁戊己庚辛";
    assert_eq!(clean_name("  Work  ").as_deref(), Some("Work"));
    assert_eq!(clean_name("My\n\t desk").as_deref(), Some("My desk"));
    assert_eq!(clean_name("   "), None);
    assert_eq!(clean_name("🐟 Home").as_deref(), Some("🐟 Home"));
    assert_eq!(
        clean_name(long),
        Some(long.chars().take(16).collect::<String>())
    );
    assert_eq!(PageLayout::default().name("todo"), None);
}

#[test]
fn naming_a_page_keeps_every_other_field_and_clearing_it_goes_back() {
    let mut saved = layout(&["timer"], &["music"]);
    saved.set_icon("todo", Some("star"));
    saved.set_dock("qq", Dock::Left);
    let mut named = saved.clone();
    named.set_name("home", Some(" Desk "));
    assert_eq!(named.name("home"), Some("Desk"));
    for cleared in [Some("   "), None] {
        let mut named = named.clone();
        named.set_name("home", cleared);
        assert_eq!(named, saved);
    }
    named.reset_order();
    assert!(named.order.is_empty() && named.hidden.is_empty() && named.docks.is_empty());
    assert_eq!(named.icon("todo"), Some("star"));
    assert_eq!(named.name("home"), Some("Desk"));
}

#[test]
fn a_page_on_a_side_that_is_switched_off_comes_back_to_the_top() {
    let mut saved = PageLayout::default();
    saved.set_dock("qq", Dock::Left);
    let left = Sides {
        left: true,
        right: false,
    };
    assert_eq!(saved.dock("qq", left), Dock::Left);
    assert_eq!(saved.dock("qq", Sides::default()), Dock::Top);
    assert_eq!(saved.dock("todo", left), Dock::Top);
    saved.set_dock("qq", Dock::Top);
    assert_eq!(saved, PageLayout::default());
}

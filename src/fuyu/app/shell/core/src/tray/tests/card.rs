use crate::tray::*;

const FULL: Contents = Contents {
    pages: 5,
    switches: 3,
    cards: 4,
    commands: 8,
};

#[test]
fn each_style_keeps_its_own_order() {
    use Part::*;
    assert_eq!(
        parts(TrayStyle::Entry, FULL),
        [Head, Main, Pages, Switches, Cards, Commands, Foot]
    );
    assert_eq!(
        parts(TrayStyle::Status, FULL),
        [Head, Cards, Main, Commands, Foot]
    );
    assert_eq!(
        parts(TrayStyle::Compact, FULL),
        [Head, Main, Cards, Commands, Rows]
    );
}

#[test]
fn a_part_with_nothing_in_it_is_left_out() {
    use Part::*;
    let empty = Contents::default();
    assert_eq!(parts(TrayStyle::Entry, empty), [Head, Main, Foot]);
    assert_eq!(parts(TrayStyle::Status, empty), [Head, Calm, Main, Foot]);
    assert_eq!(parts(TrayStyle::Compact, empty), [Head, Main, Rows]);
}

#[test]
fn only_switches_keep_the_card_open() {
    let (plugin, id) = (|| "ann.give".to_owned(), || "refresh".to_owned());
    let kept = [
        Deed::Island(IslandStep::Hide),
        Deed::Island(IslandStep::Raise),
        Deed::Quiet(true),
        Deed::StartWithSystem(false),
        Deed::Switch {
            plugin: plugin(),
            id: id(),
            on: true,
        },
    ];
    assert!(kept.iter().all(Deed::keeps_card));
    let gone = [
        feature_deed("ann.give", "refresh", true, None),
        feature_deed("ann.give", "refresh", false, None),
        Deed::Page { key: id() },
        Deed::BoundPage {
            key: "fuyu#home".to_owned(),
            binding: PageBinding::home(),
        },
        Deed::Command {
            plugin: plugin(),
            id: id(),
        },
        Deed::Settings,
        Deed::PluginSettings,
        Deed::Update("9.2.0".into()),
        Deed::Restart,
        Deed::Quit,
    ];
    assert!(!gone.iter().any(Deed::keeps_card));
}

#[test]
fn a_page_press_keeps_its_row_but_does_not_keep_the_package_alive() {
    use std::sync::Arc;

    let owner = Arc::new("1.0.0");
    let old = Arc::downgrade(&owner);
    let row = PageBinding::plugin(&owner);
    assert_eq!(row, row.clone());
    assert_ne!(row, PageBinding::plugin(&owner));
    assert!(row.belongs_to(&owner));
    assert!(!row.belongs_to(&Arc::new("1.0.0")));
    assert!(!row.is_home());
    assert!(!PageBinding::home().belongs_to(&owner));
    drop(owner);
    assert!(old.upgrade().is_none());
    assert!(!row.belongs_to(&Arc::new("1.0.0")));
}

#[test]
fn a_feature_that_is_off_leads_to_where_it_is_turned_on() {
    let (plugin, id) = ("ann.give".to_owned(), "shoot".to_owned());
    assert_eq!(
        feature_deed(&plugin, &id, false, Some("5")),
        Deed::TurnOnFeature {
            plugin: plugin.clone(),
            id: id.clone()
        }
    );
    assert_eq!(
        feature_deed(&plugin, &id, true, Some("5")),
        Deed::Feature {
            plugin,
            id,
            choice: Some("5".to_owned())
        }
    );
}

#[test]
fn the_card_shows_the_island_without_taking_the_keyboard() {
    let step = |now, asker| island_step(now, asker);
    assert_eq!(step(IslandNow::Shown, Asker::Menu), IslandStep::Hide);
    assert_eq!(step(IslandNow::Shown, Asker::Card), IslandStep::Hide);
    assert_eq!(
        step(IslandNow::Hidden, Asker::Menu),
        IslandStep::Show { focused: true }
    );
    assert_eq!(
        step(IslandNow::Hidden, Asker::Card),
        IslandStep::Show { focused: false }
    );
}

#[test]
fn an_island_behind_comes_back_and_one_that_is_off_is_turned_on() {
    assert_eq!(
        island_step(IslandNow::Behind, Asker::Card),
        IslandStep::Raise
    );
    assert_eq!(
        island_step(IslandNow::Behind, Asker::Menu),
        IslandStep::Hide
    );
    for asker in [Asker::Card, Asker::Menu] {
        assert_eq!(island_step(IslandNow::Off, asker), IslandStep::TurnOn);
    }
    assert_eq!(IslandStep::TurnOn.leads_to(), IslandNow::Shown);
    assert_eq!(IslandStep::Hide.leads_to(), IslandNow::Hidden);
}

#[test]
fn background_mode_survives_reopening_and_a_temporary_peek() {
    let closed = IslandStep::TurnOff.leads_to();
    assert_eq!(closed, IslandNow::Off);
    assert_eq!(IslandNow::at_start(true), closed);
    assert!(icon_shown(false, !matches!(closed, IslandNow::Off)));
    let peek = IslandStep::Show { focused: true }.leads_to();
    assert_eq!(peek.after_fold(true, true), IslandNow::Shown);
    assert_eq!(peek.after_fold(true, false), IslandNow::Off);
    assert_eq!(peek.after_fold(false, false), IslandNow::Shown);
    assert_eq!(IslandNow::at_start(false), IslandNow::Shown);
}

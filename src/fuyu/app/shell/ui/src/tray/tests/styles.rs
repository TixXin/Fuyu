use app_shell_core::tray::{Deed, IslandNow, IslandStep, TrayStyle};
use gpui::{MouseButton, Role, TestAppContext, Toggled};

use super::bench;

#[gpui::test]
fn each_style_shows_its_own_buttons(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    let mut there = |style, wanted: &[&str], gone: &[&str]| {
        bench.settings(style, &[]);
        let labels = bench.labels();
        let has = |label: &&&str| labels.iter().any(|there| there == **label);
        let missing: Vec<_> = wanted.iter().filter(|label| !has(label)).collect();
        assert!(missing.is_empty(), "{style:?} lacks {missing:?}");
        let extra: Vec<_> = gone.iter().filter(has).collect();
        assert!(extra.is_empty(), "{style:?} has {extra:?}");
    };
    there(
        TrayStyle::Entry,
        &[
            "Island",
            "Shoot",
            "Look up",
            "Past",
            "Open Tools",
            "Hold it",
            "Game mode",
            "Tidy up",
            "Restart",
            "Quit",
        ],
        &["Fourth", "Nothing going on", "Settings…"],
    );
    there(
        TrayStyle::Status,
        &[
            "Island",
            "Shoot",
            "Look up",
            "Nothing going on",
            "Game mode",
            "Tidy up",
            "Restart",
            "Quit",
        ],
        &["Past", "Open Tools", "Hold it"],
    );
    there(
        TrayStyle::Compact,
        &[
            "Island",
            "Shoot",
            "Look up",
            "Past",
            "Hold it",
            "Tidy up",
            "Settings…",
            "Plugin settings…",
            "Quit",
        ],
        &["Fourth", "Open Tools", "Restart", "Game mode"],
    );
}

#[gpui::test]
fn the_card_leaves_out_what_there_is_none_of(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    assert!(bench.labels().contains(&"Plugin commands".to_owned()));
    bench.state(|state| {
        state.commands.clear();
        state.pages.clear();
        state.switches.clear();
        state.quiet = None;
        state.starts_with_system = None;
    });
    let labels = bench.labels();
    for gone in ["Plugin commands", "Open", "Game mode", "Hold it"] {
        assert!(!labels.iter().any(|label| label == gone), "{gone}");
    }
}

#[gpui::test]
fn the_island_button_says_what_it_is_and_what_a_press_does(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    for (now, on, says, step) in [
        (
            IslandNow::Shown,
            Toggled::True,
            "Showing, click to hide",
            IslandStep::Hide,
        ),
        (
            IslandNow::Behind,
            Toggled::False,
            "Behind other windows, click to bring it to the front",
            IslandStep::Raise,
        ),
        (
            IslandNow::Hidden,
            Toggled::False,
            "Hidden, click to show",
            IslandStep::Show { focused: false },
        ),
        (
            IslandNow::Off,
            Toggled::False,
            "Off, click to turn it on",
            IslandStep::TurnOn,
        ),
    ] {
        bench.state(|state| state.island = now);
        let island = bench.node("Island");
        assert_eq!(island.role(), Role::Switch);
        assert_eq!(island.toggled(), Some(on), "{now:?}");
        assert_eq!(island.description(), Some(says));
        bench.press("Island");
        assert_eq!(bench.deeds(), [Deed::Island(step)]);
        assert!(bench.open());
        let after = Toggled::from(step != IslandStep::Hide);
        assert_eq!(bench.node("Island").toggled(), Some(after));
    }
}

#[gpui::test]
fn a_switch_turns_at_once_and_leaves_the_card_open(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    let hold = |on| Deed::Switch {
        plugin: "ann.tools".to_owned(),
        id: "hold".to_owned(),
        on,
    };
    for (label, was, deed) in [
        ("Hold it", false, hold(true)),
        ("Hold it", true, hold(false)),
        ("Game mode", false, Deed::Quiet(true)),
    ] {
        let node = bench.node(label);
        assert_eq!(
            (node.role(), node.toggled()),
            (Role::Switch, Some(was.into()))
        );
        bench.press(label);
        assert_eq!(bench.deeds(), [deed]);
        assert_eq!(bench.node(label).toggled(), Some((!was).into()));
    }
    assert!(bench.open());
}

#[gpui::test]
fn a_feature_that_is_off_says_where_to_turn_it_on(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    let off = bench.node("Look up");
    assert_eq!(
        off.description(),
        Some("Off. Turn it on in Settings → Tools")
    );
    bench.press("Look up");
    let turn_on = Deed::TurnOnFeature {
        plugin: "ann.tools".to_owned(),
        id: "look-up".to_owned(),
    };
    assert_eq!(bench.deeds(), [turn_on]);
    assert!(!bench.open());
}

#[gpui::test]
fn a_right_click_offers_the_other_ways_of_a_feature(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    bench.press_with("Past", MouseButton::Right);
    assert!(!bench.labels().contains(&"3 s".to_owned()));
    bench.press_with("Shoot", MouseButton::Right);
    bench.press("3 s");
    bench.wait(400);
    let shoot = Deed::Feature {
        plugin: "ann.tools".to_owned(),
        id: "shoot".to_owned(),
        choice: Some("3".to_owned()),
    };
    assert_eq!(bench.deeds(), [shoot]);
}

#[gpui::test]
fn a_new_version_is_offered_next_to_the_name(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    let offers = |bench: &mut super::Bench| {
        let labels = bench.labels();
        labels
            .into_iter()
            .find(|label| label.contains("click to update"))
    };
    assert_eq!(offers(&mut bench), None);
    bench.state(|state| state.update = Some("9.2.0".into()));
    let label = offers(&mut bench).expect("the update button");
    assert_eq!(label, "v9.1.0, Version 9.2.0 is out, click to update");
    bench.press(&label);
    assert_eq!(bench.deeds(), [Deed::Update("9.2.0".into())]);
}

#[test]
fn every_picture_the_card_uses_is_there() {
    for name in [
        "eye",
        "eye-off",
        "layers",
        "gamepad-2",
        "zap",
        "sliders-horizontal",
        "settings",
        "coffee",
        "play",
        "power",
        "rotate-ccw",
    ] {
        assert!(app_kit::has_icon(name), "{name}");
    }
}

#[gpui::test]
fn a_feature_shows_the_keys_that_are_registered_for_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    bench.settings(TrayStyle::Entry, &[]);
    let drawn = |bench: &mut super::Bench| {
        let node = bench.node("Shoot");
        node.keyboard_shortcut().map(str::to_owned)
    };
    let mac = cfg!(target_os = "macos");
    let first = if mac { "⌃1" } else { "Ctrl+1" };
    assert_eq!(drawn(&mut bench).as_deref(), Some(first));
    bench.state(|state| state.features[0].shortcut = "Shift+Win+2".into());
    let second = if mac { "⇧⌘2" } else { "Shift+Win+2" };
    assert_eq!(drawn(&mut bench).as_deref(), Some(second));
}

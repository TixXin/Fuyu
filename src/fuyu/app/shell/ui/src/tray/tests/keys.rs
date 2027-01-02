use app_shell_core::tray::{Deed, IslandNow, IslandStep, TrayStyle};
use gpui::TestAppContext;

use super::{bench, plugin_card};

#[gpui::test]
fn the_keyboard_starts_at_the_first_button_and_goes_round(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    let mut at = |keys: &'static str| {
        if !keys.is_empty() {
            bench.keys(keys);
        }
        bench.focused().unwrap_or_default()
    };
    assert_eq!(at(""), "Plugin settings");
    assert_eq!(at("right"), "Settings");
    assert_eq!(at("right"), "Island");
    assert_eq!(at("left left left"), "Quit");
    assert_eq!(at("right"), "Plugin settings");
    assert_eq!(at("end"), "Quit");
    assert_eq!(at("home"), "Plugin settings");
    assert_eq!(at("tab tab"), "Island");
    assert_eq!(at("down"), "Open Tools");
    assert_eq!(at("down"), "Game mode");
    assert_eq!(at("up up"), "Island");
}

#[gpui::test]
fn enter_presses_and_escape_closes(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    bench.keys("right right enter");
    assert_eq!(bench.deeds(), [Deed::Island(IslandStep::Hide)]);
    assert!(bench.open());
    bench.keys("escape");
    assert!(!bench.open());
    assert!(bench.deeds().is_empty());
}

#[gpui::test]
fn the_other_ways_of_a_feature_open_from_the_keyboard(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    bench.keys("right right right shift-f10");
    assert!(bench.labels().contains(&"5 s".to_owned()));
    bench.keys("escape");
    assert!(bench.open());
    assert!(!bench.labels().contains(&"5 s".to_owned()));
    bench.keys("shift-f10 down enter");
    bench.wait(400);
    let shoot = Deed::Feature {
        plugin: "ann.tools".to_owned(),
        id: "shoot".to_owned(),
        choice: Some("5".to_owned()),
    };
    assert_eq!(bench.deeds(), [shoot]);
}

#[gpui::test]
fn the_keyboard_brings_what_is_below_the_edge_into_view(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let all = ["a", "b", "c", "d"];
    bench.host.tall.set(400.0);
    bench.state(|state| {
        state.cards = all.map(plugin_card).to_vec();
        state.island = IslandNow::Hidden;
    });
    bench.settings(TrayStyle::Entry, &all);
    bench.click();
    let window = bench.there().update(|window, _| {
        f64::from(f32::from(window.viewport_size().height)) * f64::from(window.scale_factor())
    });
    let below = |bench: &mut super::Bench| {
        let bounds = bench.node("Quit").bounds();
        bounds.is_none_or(|bounds| bounds.y1 > window + 0.5)
    };
    assert!(below(&mut bench));
    bench.keys("end");
    assert!(!below(&mut bench));
    assert_eq!(bench.focused().as_deref(), Some("Quit"));
}

#[gpui::test]
fn space_activates_a_tray_switch_once(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    bench.keys("right right space");
    assert_eq!(bench.deeds(), [Deed::Island(IslandStep::Hide)]);
    assert!(bench.open());
}

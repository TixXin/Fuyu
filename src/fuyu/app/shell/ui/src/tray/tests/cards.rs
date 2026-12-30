mod retry;

use app_shell_core::tray::{Deed, TrayStyle};
use gpui::{SharedString, TestAppContext};

use super::{Bench, bench, plugin_card};
use crate::Standing;

fn sections(bench: &mut Bench) -> Vec<String> {
    let mut labels = bench.labels();
    labels.retain(|label| label.starts_with("Card "));
    labels
}

#[gpui::test]
fn plugin_cards_show_in_the_order_they_were_turned_on(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.click();
    assert!(sections(&mut bench).is_empty());
    for style in TrayStyle::ALL {
        bench.settings(style, &["b", "gone", "a"]);
        assert_eq!(sections(&mut bench), ["Card b", "Card a"], "{style:?}");
        assert!(bench.labels().contains(&"b body".to_owned()));
    }
    bench.state(|state| state.cards[1].empty = true);
    assert_eq!(sections(&mut bench), ["Card a"]);
}

#[gpui::test]
fn plugins_hear_when_their_cards_are_on_screen(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.settings(TrayStyle::Entry, &["b", "a"]);
    assert!(bench.host.seen.take().is_empty());
    bench.click();
    assert_eq!(
        bench.host.seen.take(),
        [["b", "a"].map(SharedString::from).to_vec()]
    );
    bench.settings(TrayStyle::Entry, &["a"]);
    assert_eq!(bench.host.seen.take(), [[SharedString::from("a")].to_vec()]);
    bench.click();
    assert_eq!(bench.host.seen.take(), [Vec::<SharedString>::new()]);
}

#[gpui::test]
fn no_more_than_four_plugin_cards_show(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let all = ["a", "b", "c", "d", "e"];
    bench.state(|state| state.cards = all.map(plugin_card).to_vec());
    bench.settings(TrayStyle::Status, &all);
    bench.click();
    assert_eq!(sections(&mut bench).len(), 4);
    assert!(!bench.labels().contains(&"Card e".to_owned()));
}

#[gpui::test]
fn a_plugin_that_stopped_can_be_started_from_its_card(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.state(|state| state.cards[0].standing = Standing::Stuck);
    bench.settings(TrayStyle::Entry, &["a", "b"]);
    bench.click();
    assert!(!bench.labels().contains(&"a body".to_owned()));
    bench.press("Retry");
    assert!(bench.open());
    let retry = Deed::Retry {
        plugin: "a".to_owned(),
    };
    assert_eq!(bench.deeds(), [retry]);
}

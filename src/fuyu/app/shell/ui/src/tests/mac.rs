use std::{cell::RefCell, rc::Rc};

use app_shell_core::{
    open::{collapse::Trigger, haptic::Strength, session::OpenedBy},
    settings::IslandSettings,
};
use gpui::{TestAppContext, point, px};

use super::{AWAY, BAR, Bench, bench_with};
use crate::Face;

fn record_taps(bench: &mut Bench<'_>) -> Rc<RefCell<Vec<Strength>>> {
    let taps = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&taps);
    bench.ask(|island, _, _| {
        island.on_hover_haptic(Rc::new(move |strength| sink.borrow_mut().push(strength)));
    });
    taps
}

#[gpui::test]
fn entering_the_collapsed_island_taps_once_with_cooldown_and_stays_quiet_when_open_or_tucked(
    cx: &mut TestAppContext,
) {
    let settings = IslandSettings {
        trigger: Trigger::Click,
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings);
    let taps = record_taps(&mut bench);

    bench.move_to(BAR);
    bench.move_to(AWAY);
    assert!(taps.borrow().is_empty());

    bench.ask(|island, _, _| island.set_hover_haptic(Some(Strength::Medium)));
    bench.move_to(BAR);
    bench.move_to(point(px(510.0), px(12.0)));
    assert_eq!(*taps.borrow(), [Strength::Medium]);

    bench.move_to(AWAY);
    bench.wait(200);
    bench.move_to(BAR);
    assert_eq!(*taps.borrow(), [Strength::Medium]);

    bench.move_to(AWAY);
    bench.wait(450);
    bench.move_to(BAR);
    assert_eq!(*taps.borrow(), [Strength::Medium, Strength::Medium]);

    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    bench.move_to(AWAY);
    bench.wait(1_000);
    bench.move_to(point(px(500.0), px(120.0)));
    assert_eq!(*taps.borrow(), [Strength::Medium, Strength::Medium]);

    bench.ask(|island, window, cx| island.fold(window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    assert_eq!(*taps.borrow(), [Strength::Medium, Strength::Medium]);

    bench.move_to(AWAY);
    bench.ask(|island, window, cx| island.tuck_away(window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Strip);
    bench.move_to(point(px(500.0), px(1.0)));
    assert_eq!(*taps.borrow(), [Strength::Medium, Strength::Medium]);

    bench.ask(|island, window, cx| {
        island.bring_out(window, cx);
        island.show(false, window, cx);
    });
    bench.wait(1_000);
    bench.ask(|island, window, cx| island.show(true, window, cx));
    bench.move_to(BAR);
    assert_eq!(
        *taps.borrow(),
        [Strength::Medium, Strength::Medium, Strength::Medium]
    );
}

#[gpui::test]
fn hover_expand_still_taps_on_the_way_into_the_collapsed_bar(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, IslandSettings::default());
    let taps = record_taps(&mut bench);
    bench.ask(|island, _, _| island.set_hover_haptic(Some(Strength::Strong)));

    bench.move_to(BAR);
    bench.wait(100);
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(*taps.borrow(), [Strength::Strong]);

    bench.move_to(point(px(520.0), px(150.0)));
    bench.wait(700);
    assert_eq!(*taps.borrow(), [Strength::Strong]);
}

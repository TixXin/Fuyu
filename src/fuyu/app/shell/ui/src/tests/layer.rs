use gpui::TestAppContext;

use super::{Bench, bench};

const SAID: &str = "岛退到窗口下面，再按 Ctrl+Alt+L 回来";

fn go(bench: &mut Bench<'_>) {
    bench.ask(|island, window, cx| island.go_behind("Ctrl+Alt+L", window, cx));
}

fn is_below(bench: &mut Bench<'_>) -> bool {
    bench.ask(|island, _, _| island.is_below())
}

fn hears(bench: &mut Bench<'_>) -> bool {
    let nodes = bench.nodes();
    nodes
        .iter()
        .any(|node| node.label().map(str::trim) == Some(SAID))
}

#[gpui::test]
fn it_says_so_before_it_goes_behind_and_comes_back_at_once(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    go(&mut bench);
    bench.wait(1_100);
    assert!(hears(&mut bench) && !is_below(&mut bench));
    bench.wait(150);
    assert!(hears(&mut bench) && is_below(&mut bench));
    for _ in 0..3 {
        bench.wait(300);
    }
    assert!(!hears(&mut bench) && is_below(&mut bench));
    bench.ask(|island, window, cx| island.come_front(window, cx));
    assert!(!is_below(&mut bench) && !bench.ask(|island, _, _| island.is_behind()));
}

#[gpui::test]
fn a_second_press_while_it_still_says_so_keeps_it_in_front(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    go(&mut bench);
    bench.wait(600);
    bench.ask(|island, window, cx| island.come_front(window, cx));
    for _ in 0..5 {
        bench.wait(300);
    }
    assert!(!is_below(&mut bench) && !hears(&mut bench));
}

#[gpui::test]
fn the_open_key_opens_and_closes_but_one_press_counts_once(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let press = |bench: &mut Bench<'_>, away| {
        bench.ask(move |island, window, cx| island.open_key_pressed(away, window, cx));
        bench.ask(|island, _, _| island.is_open())
    };
    assert!(press(&mut bench, false));
    bench.wait(100);
    assert!(press(&mut bench, false));
    bench.wait(300);
    assert!(!press(&mut bench, false));
    bench.wait(300);
    assert!(press(&mut bench, false));
    bench.wait(300);
    assert!(press(&mut bench, true));
}

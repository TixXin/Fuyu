use gpui::TestAppContext;

use super::{bench, trail};
use crate::TrailId;

#[gpui::test]
fn a_row_the_kernel_cannot_take_says_it_was_not_sent(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, _, cx| island.set_bound_trail(vec![(trail("x", None), TrailId::new())], cx));
    for later in [false, true] {
        bench.host.refused_trail.set(Some(later));
        bench.wait(10_000);
        assert!(!bench.shows("没送出，可以再点一次"));
        bench.press("trail x：some words");
        bench.wait(600);
        assert!(bench.shows("没送出，可以再点一次"), "later: {later}");
    }
}

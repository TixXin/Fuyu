use gpui::TestAppContext;

use super::*;
use crate::testing::{Seen, show};

#[gpui::test]
fn time_walks_by_itself_and_stops_at_the_end(cx: &mut TestAppContext) {
    let start = cx.update(|cx| now_ms(cx));
    let cx = show(cx, move |_, _| TimeText::new("left", Clock::Countdown(start + 3000)));
    let before = cx.nodes().into_iter().find(|node| node.role() == Role::Time).and_then(|node| node.label().map(str::to_owned));
    assert_eq!(before.as_deref(), Some("00:03"));
    cx.wait(1000);
    cx.need(Role::Time, "00:02");
    cx.wait(2000);
    cx.need(Role::Time, "00:00");
}

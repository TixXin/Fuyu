use gpui::{AppContext, TestAppContext};

use super::*;
use crate::testing::{Seen, show};

#[gpui::test]
fn a_figure_is_read_out_whole(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Metric::new("price", Figure::Text("12.5".into())).unit("元").caption("现价").delta("+1.2%", Tone::Good));
    cx.need(Role::Label, "现价 12.5 元 +1.2%");
}

#[gpui::test]
fn a_bound_figure_follows_its_number(cx: &mut TestAppContext) {
    let live = cx.new(|_| Live::default());
    let given = live.clone();
    let cx = show(cx, move |_, _| Metric::new("load", Figure::Live(given.clone())).unit("%"));
    cx.need(Role::Label, "— %");
    live.update(cx, |live, cx| {
        *live = Live::number(37.0);
        cx.notify();
    });
    cx.run_until_parked();
    cx.need(Role::Label, "37 %");
}

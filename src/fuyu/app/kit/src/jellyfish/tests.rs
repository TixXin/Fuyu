use gpui::TestAppContext;

use super::*;
use crate::testing::{Seen, show};

#[gpui::test]
fn it_is_read_out_by_its_name(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Jellyfish::new("jelly", "小林").letter("mail").tone(Tone::Info));
    cx.need(Role::Image, "小林");
}

#[test]
fn it_comes_out_sways_twice_and_then_holds_still() {
    assert_eq!(pose(0.0, None).out, 0.0);
    assert!((pose(ARRIVES_MS, None).out - 1.0).abs() < 0.02);
    let swaying = pose(ARRIVES_MS + 500.0, None);
    assert!(swaying.lift.iter().any(|lift| *lift > 0.5));
    let rest = Pose { out: 1.0, lift: [0.0; 4] };
    assert_eq!((pose(STILL_AFTER_MS, None), pose(60_000.0, None)), (rest, rest));
}

#[test]
fn it_goes_back_all_the_way() {
    assert_eq!(pose(5_000.0, Some(0.0)).out, 1.0);
    assert_eq!((pose(5_000.0, Some(LEAVES_MS)).out, pose(5_000.0, Some(9_000.0)).out), (0.0, 0.0));
}

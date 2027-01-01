use gpui::{Bounds, point, px, size};

use super::parts;

#[test]
fn what_it_clears_never_leaves_the_round_corners_and_nearly_fills_them() {
    let whole = Bounds::new(point(px(10.0), px(20.0)), size(px(180.0), px(300.0)));
    let radius = 11.0;
    let parts = parts(whole, px(radius));
    let centre = (21.0_f32, 31.0_f32);
    for part in &parts {
        let (x, y) = (f32::from(part.left()), f32::from(part.top()));
        assert!((x - centre.0).hypot(y - centre.1) <= radius + 0.01, "{part:?}");
        assert_eq!(part.center(), whole.center());
    }
    for step in 0..=90_u8 {
        let angle = f32::from(step).to_radians();
        let reach = radius - 2.3;
        let at = point(px(reach.mul_add(-angle.cos(), centre.0)), px(reach.mul_add(-angle.sin(), centre.1)));
        assert!(parts.iter().any(|part| part.contains(&at)), "{step}");
    }
}

#[test]
fn a_sheet_smaller_than_its_corners_still_has_somewhere_to_clear() {
    let whole = Bounds::new(point(px(0.0), px(0.0)), size(px(8.0), px(4.0)));
    assert!(parts(whole, px(20.0)).iter().all(|part| part.size.width >= px(0.0) && part.size.height >= px(0.0)));
}

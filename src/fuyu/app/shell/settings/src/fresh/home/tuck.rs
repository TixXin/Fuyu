use app_kit::Tween;
use app_shell_core::{place::TuckStyle, settings::TuckSettings};
use app_shell_ui::Island;
use gpui::{AnyElement, App, Bounds, Entity, IntoElement, ParentElement, Pixels, Size, Styled, Window, div, point, px};

fn strip(tuck: &TuckSettings, drawn: Bounds<Pixels>, is_out: bool) -> (f32, f32) {
    let (wide, tall) = (f32::from(drawn.size.width), f32::from(drawn.size.height));
    if is_out {
        return (wide, tall);
    }
    let seen = if tuck.style == TuckStyle::Hidden { 0.0 } else { tuck.strip_height() as f32 };
    let narrow = if tuck.lip_width > 0.0 { tuck.lip_width as f32 } else { wide };
    (narrow.min(wide), seen.clamp(0.0, tall))
}

pub(super) fn tucked(island: &Entity<Island>, tuck: &TuckSettings, room: Size<Pixels>, is_out: bool, quiet: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let Some(drawn) = island.read(cx).outline_drawn() else { return island.clone().into_any_element() };
    let (wide, seen) = strip(tuck, drawn, is_out);
    let slides = window.use_keyed_state("tucked", cx, |_, _| [wide, seen].map(Tween::new));
    let [wide, seen] = if quiet {
        slides.update(cx, |slides, _| *slides = [wide, seen].map(Tween::new));
        [wide, seen]
    } else {
        slides.update(cx, |slides, cx| {
            slides[0].aim(wide, cx);
            slides[1].aim(seen, cx);
            [slides[0].now(window, cx), slides[1].now(window, cx)]
        })
    };
    let from = point(drawn.center().x - px(wide * 0.5), px(seen) - drawn.bottom());
    div().absolute().top_0().left(from.x).w(px(wide)).h(px(seen.max(0.0))).overflow_hidden()
        .child(div().absolute().left(-from.x).top(from.y).w(room.width).h(room.height).child(island.clone()))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    #[test]
    fn the_strip_follows_the_style_and_grows_back_when_pointed_at() {
        let drawn = Bounds::new(point(px(100.0), px(0.0)), size(px(300.0), px(34.0)));
        let mut tuck = TuckSettings { lip_height: 8.0, lip_width: 160.0, ..TuckSettings::default() };
        assert_eq!(strip(&tuck, drawn, false), (160.0, 8.0));
        assert_eq!(strip(&tuck, drawn, true), (300.0, 34.0));
        tuck.style = TuckStyle::Hidden;
        assert_eq!(strip(&tuck, drawn, false).1, 0.0);
    }
}

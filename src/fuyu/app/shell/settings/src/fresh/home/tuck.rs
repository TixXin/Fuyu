use app_kit::{Size as Step, Theme, Tone, Tween, side_shell::SideShell, text::Text, unit};
use app_shell_core::{place::TuckStyle, settings::TuckSettings};
use app_shell_ui::Island;
use gpui::{
    AnyElement, App, Bounds, Context, Entity, InteractiveElement, IntoElement, ParentElement, Pixels, Size,
    StatefulInteractiveElement, Styled, Window, div, point, px,
};

use super::super::{FreshSettings, body::FORM_WIDTH};
use crate::Word;

const TALL: f32 = 104.0;

fn strip(tuck: &TuckSettings, drawn: Bounds<Pixels>, is_out: bool) -> (f32, f32) {
    let (wide, tall) = (f32::from(drawn.size.width), f32::from(drawn.size.height));
    if is_out {
        return (wide, tall);
    }
    let seen = if tuck.style == TuckStyle::Hidden { 0.0 } else { tuck.strip_height() as f32 };
    let narrow = if tuck.lip_width > 0.0 { tuck.lip_width as f32 } else { wide };
    (narrow.min(wide), seen.clamp(0.0, tall))
}

fn tucked(island: &Entity<Island>, tuck: &TuckSettings, room: Size<Pixels>, is_out: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let Some(drawn) = island.read(cx).outline_drawn() else { return island.clone().into_any_element() };
    let (wide, seen) = strip(tuck, drawn, is_out);
    let slides = window.use_keyed_state("tucked", cx, |_, _| [wide, seen].map(Tween::new));
    let [wide, seen] = slides.update(cx, |slides, cx| {
        slides[0].aim(wide, cx);
        slides[1].aim(seen, cx);
        [slides[0].now(window, cx), slides[1].now(window, cx)]
    });
    let from = point(drawn.center().x - px(wide * 0.5), px(seen) - drawn.bottom());
    div().absolute().top_0().left(from.x).w(px(wide)).h(px(seen.max(0.0))).overflow_hidden()
        .child(div().absolute().left(-from.x).top(from.y).w(room.width).h(room.height).child(island.clone()))
        .into_any_element()
}

impl FreshSettings {
    pub(in crate::fresh) fn tuck_strip(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let island = self.stage.island.clone()?;
        let (tuck, is_out) = (self.known.island.tuck.clone(), self.stage.is_out);
        let card = self.bare_desk(TALL, cx).picture(self.picture_theme(cx), move |size, window, cx| {
            let room = (f32::from(size.width), f32::from(size.height));
            island.update(cx, |island, cx| island.draw_picture_in(room, cx));
            tucked(&island, &tuck, size, is_out, window, cx)
        });
        let watch = div().id("tuck-watch").absolute().inset_0().on_hover(cx.listener(|this, over, _, cx| {
            this.stage.is_out = *over;
            cx.notify();
        }));
        let hint = Text::plain("tuck-hint", Word::TuckHint.shared(theme.lang)).size(Step::S).paint(Tone::Dim);
        Some(div().flex_none().px(unit(SideShell::INSET)).pt(unit(20.0))
            .child(div().w_full().max_w(unit(FORM_WIDTH)).mx_auto().flex().flex_col().gap(theme.space(Step::S))
                .child(div().relative().w_full().child(card).child(watch))
                .child(div().px(theme.space(Step::Xs)).child(hint)))
            .into_any_element())
    }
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

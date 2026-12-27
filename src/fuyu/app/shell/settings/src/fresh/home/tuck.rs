use std::time::Duration;

use app_kit::{Radius, Size as Step, Theme, Tone, Tween, side_shell::SideShell, strip::Strip, text::Text, unit};
use app_shell_core::{place::TuckStyle, settings::{Touched, TuckSettings}};
use app_shell_ui::Island;
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Entity, InteractiveElement, IntoElement, ParentElement, Pixels, Role, Size,
    StatefulInteractiveElement, Styled, Task, Window, div, point, px, relative, transparent_black,
};

use super::super::{FreshSettings, body::FORM_WIDTH};
use crate::Word;

const TALL: f32 = 168.0;
const SHARE: f32 = 0.42;
const REACH: f32 = 44.0;
const LONGEST_WAIT: f64 = 5000.0;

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
    fn show_tucked(&mut self, out: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.stage.is_out = out;
        self.show_stage(out && self.known.island.tuck.touched == Touched::Opens, window, cx);
        cx.notify();
    }

    fn slide_tucked(&mut self, over: bool, window: &Window, cx: &mut Context<Self>) {
        let tuck = &self.known.island.tuck;
        let wait = if over { tuck.touch_delay_ms } else { tuck.retract_delay_ms };
        self.stage.sliding = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(wait.clamp(0.0, LONGEST_WAIT) as u64)).await;
            let _ = this.update_in(cx, |this, window, cx| this.show_tucked(over, window, cx));
        });
    }

    pub(in crate::fresh) fn tuck_strip(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let island = self.stage.island.clone()?;
        let (tuck, is_out) = (self.known.island.tuck, self.stage.is_out);
        let one = f32::from(window.rem_size()) / 16.0;
        let sheet = f32::from(window.viewport_size().height) / one - Strip::HEIGHT;
        let tall = TALL.min(sheet * SHARE);
        let card = self.bare_desk(tall, cx).picture(self.picture_theme(cx), move |size, window, cx| {
            let room = (f32::from(size.width), f32::from(size.height));
            island.update(cx, |island, cx| island.draw_picture_in(room, cx));
            tucked(&island, &tuck, size, is_out, window, cx)
        });
        let focus = theme.colors.focus;
        let words = Word::TuckHint.shared(theme.lang);
        let watch = div().id("tuck-watch").role(Role::Button).aria_label(words.clone()).aria_expanded(is_out)
            .absolute().top_0().left(relative(0.2)).right(relative(0.2)).h(unit(if is_out { tall } else { REACH }))
            .rounded(theme.radius(Radius::Large)).border_2().border_color(transparent_black())
            .tab_index(0).focus_visible(move |style| style.border_color(focus))
            .on_hover(cx.listener(|this, over, window, cx| this.slide_tucked(*over, window, cx)))
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                if event.is_keyboard() {
                    this.stage.sliding = Task::ready(());
                    this.show_tucked(!this.stage.is_out, window, cx);
                }
            }));
        let hint = Text::plain("tuck-hint", words).size(Step::S).paint(Tone::Dim);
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

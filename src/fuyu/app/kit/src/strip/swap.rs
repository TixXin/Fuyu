use gpui::{App, IntoElement, ParentElement, RenderOnce, Styled, Window, div};

use crate::{icon::{Icon, IconSource}, theme::{Size, Theme}, tween::Tween};

use super::RESTING;

const TURN: f32 = 0.25;

#[derive(IntoElement)]
pub(crate) struct SwapIcon {
    pub(crate) icons: [IconSource; 2],
    pub(crate) second: bool,
    pub(crate) scale: f32,
}

impl RenderOnce for SwapIcon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { icons, second, scale } = self;
        let to = if second { 1.0 } else { 0.0 };
        let at = window.use_keyed_state("swap", cx, |_, _| Tween::new(to));
        at.update(cx, |at, cx| at.aim(to, cx));
        let at = at.read(cx).now(window, cx);
        let drawn = icons.into_iter().zip([(1.0 - at, TURN * at), (at, TURN * (at - 1.0))]).map(|(icon, (shown, turn))| {
            let icon = Icon::new(icon).size(Size::M).scale(scale * (0.4 + 0.6 * shown)).turn(turn).paint(RESTING);
            div().absolute().top_0().left_0().opacity(shown).child(icon)
        });
        div().relative().size(Theme::of(cx).icon_size(Size::M)).children(drawn)
    }
}

use gpui::{AnimationExt, AnyElement, AnyWindowHandle, App, Global, InteractiveElement, IntoElement, ParentElement, Styled, Task, Window, deferred, div};

use super::Toast;
use crate::{popup::paper, theme::{Size, Theme, unit}};

const LEAST: (f32, f32) = (200.0, 56.0);
const IN_FRONT: usize = 1_000;

struct Said {
    window: AnyWindowHandle,
    toast: Toast,
    _goes: Task<()>,
}

#[derive(Default)]
struct Over(Option<Said>);

impl Global for Over {}

impl Toast {
    pub fn laid_over(&self, theme: &Theme) -> AnyElement {
        let row = self
            .written_on(paper(theme).shadow(Vec::new()), theme)
            .pr(theme.space(Size::L))
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .with_animation("enter", theme.motion.enter(), |made, at| made.opacity(at));
        let place = div().absolute().left_0().right_0().bottom(theme.space(Size::L)).px(theme.space(Size::L)).flex().justify_center().child(row);
        deferred(place).with_priority(IN_FRONT).into_any_element()
    }

    pub fn show_over(self, window: AnyWindowHandle, cx: &mut App) -> bool {
        let fits = window.update(cx, |_, window, _| {
            let (room, rem) = (window.viewport_size(), window.rem_size());
            room.width >= unit(LEAST.0).to_pixels(rem) && room.height >= unit(LEAST.1).to_pixels(rem)
        });
        if !fits.unwrap_or(false) {
            return false;
        }
        let stay = self.time();
        let goes = cx.spawn(async move |cx| {
            cx.background_executor().timer(stay).await;
            cx.update(|cx| turn(None, cx));
        });
        turn(Some(Said { window, toast: self, _goes: goes }), cx);
        true
    }
}

fn turn(to: Option<Said>, cx: &mut App) {
    let next = to.as_ref().map(|said| said.window);
    let before = std::mem::replace(&mut cx.default_global::<Over>().0, to);
    for window in before.map(|said| said.window).into_iter().chain(next) {
        let _ = window.update(cx, |_, window, _| window.refresh());
    }
}

pub(crate) fn over(window: &Window, cx: &App) -> Option<AnyElement> {
    let said = cx.try_global::<Over>()?.0.as_ref()?;
    (said.window == window.window_handle()).then(|| said.toast.laid_over(&Theme::of(cx)))
}

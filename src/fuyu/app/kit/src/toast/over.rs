use std::collections::HashMap;

use gpui::{AnimationExt, AnyElement, AnyWindowHandle, App, Global, InteractiveElement, IntoElement, ParentElement, Styled, Task, Window, WindowId, deferred, div};

use super::Toast;
use crate::{popup::paper, theme::{Size, Theme, unit}};

const LEAST: (f32, f32) = (200.0, 56.0);
const IN_FRONT: usize = 1_000;

struct Said {
    ticket: u64,
    toast: Toast,
    _goes: Task<()>,
}

#[derive(Default)]
struct Over {
    shown: HashMap<WindowId, Said>,
    next: u64,
    watching: bool,
}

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
        let ticket = {
            let over = cx.default_global::<Over>();
            over.next = over.next.wrapping_add(1);
            let ticket = over.next;
            if !over.watching {
                over.watching = true;
                cx.on_window_closed(|cx, id| {
                    if cx.has_global::<Over>() {
                        cx.global_mut::<Over>().shown.remove(&id);
                    }
                })
                .detach();
            }
            ticket
        };
        let goes = cx.spawn(async move |cx| {
            cx.background_executor().timer(stay).await;
            cx.update(|cx| clear(window, ticket, cx));
        });
        cx.default_global::<Over>().shown.insert(window.window_id(), Said { ticket, toast: self, _goes: goes });
        let _ = window.update(cx, |_, window, _| window.refresh());
        true
    }
}

fn clear(window: AnyWindowHandle, ticket: u64, cx: &mut App) {
    let id = window.window_id();
    let matches = cx.try_global::<Over>().and_then(|over| over.shown.get(&id)).is_some_and(|said| said.ticket == ticket);
    if matches {
        cx.global_mut::<Over>().shown.remove(&id);
        let _ = window.update(cx, |_, window, _| window.refresh());
    }
}

pub(crate) fn over(window: &Window, cx: &App) -> Option<AnyElement> {
    let said = cx.try_global::<Over>()?.shown.get(&window.window_handle().window_id())?;
    Some(said.toast.laid_over(&Theme::of(cx)))
}

use std::rc::Rc;

use gpui::{App, FileDropEvent, Global, IntoElement, MouseUpEvent, Styled, Window, WindowId, canvas};

type Landed = Rc<dyn Fn(&mut Window, &mut App) -> bool>;
type Tell = Rc<dyn Fn(&mut App)>;

struct Leaving {
    window: WindowId,
    tell: Tell,
}

#[derive(Default)]
pub struct DragOut {
    landed: Option<Landed>,
    leaving: Option<Leaving>,
}

impl Global for DragOut {}

impl DragOut {
    pub fn install(landed: impl Fn(&mut Window, &mut App) -> bool + 'static, cx: &mut App) {
        cx.default_global::<Self>().landed = Some(Rc::new(landed));
    }

    pub fn is_on(cx: &App) -> bool {
        cx.try_global::<Self>().is_some_and(|out| out.leaving.is_some())
    }
}

pub(crate) fn leave(window: &Window, cx: &mut App, tell: impl Fn(&mut App) + 'static) {
    let window = window.window_handle().window_id();
    cx.default_global::<DragOut>().leaving = Some(Leaving { window, tell: Rc::new(tell) });
}

fn back(window: &Window, cx: &mut App) -> Option<Tell> {
    let window = window.window_handle().window_id();
    cx.try_global::<DragOut>()?.leaving.as_ref().filter(|leaving| leaving.window == window)?;
    cx.default_global::<DragOut>().leaving.take().map(|leaving| leaving.tell)
}

pub(crate) fn watch() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, (), window, _| {
            window.on_mouse_event(|event: &FileDropEvent, phase, window, cx| {
                if !phase.capture() || !matches!(event, FileDropEvent::Ended) {
                    return;
                }
                let Some(tell) = back(window, cx) else { return };
                let landed = cx.default_global::<DragOut>().landed.clone();
                if landed.is_some_and(|landed| landed(window, cx)) {
                    tell(cx);
                }
            });
            window.on_mouse_event(|_: &MouseUpEvent, phase, window, cx| {
                if phase.capture() {
                    back(window, cx);
                }
            });
        },
    )
    .absolute()
    .size_0()
}

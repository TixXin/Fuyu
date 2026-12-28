use std::{path::PathBuf, rc::Rc};

use gpui::{App, ExternalDragPayload, FileDropEvent, Global, InputEvent, IntoElement, MouseUpEvent, Styled, Task, Window, WindowId, canvas};

type Landed = Rc<dyn Fn(&mut Window, &mut App) -> bool>;
type Tell = Rc<dyn Fn(&mut App)>;
type Carry = Rc<dyn Fn(Vec<PathBuf>, &mut Window, &mut App) -> Option<Task<bool>>>;

struct Leaving {
    window: WindowId,
    tell: Tell,
}

#[derive(Default)]
pub struct DragOut {
    landed: Option<Landed>,
    leaving: Option<Leaving>,
    carry: Option<Carry>,
    away: bool,
}

impl Global for DragOut {}

impl DragOut {
    pub fn install(landed: impl Fn(&mut Window, &mut App) -> bool + 'static, cx: &mut App) {
        cx.default_global::<Self>().landed = Some(Rc::new(landed));
    }

    pub fn drive(carry: impl Fn(Vec<PathBuf>, &mut Window, &mut App) -> Option<Task<bool>> + 'static, cx: &mut App) {
        cx.default_global::<Self>().carry = Some(Rc::new(carry));
    }

    pub fn is_on(cx: &App) -> bool {
        cx.try_global::<Self>().is_some_and(|out| out.away || out.leaving.is_some())
    }

    pub fn is_busy(cx: &App) -> bool {
        cx.try_global::<Self>().is_some_and(|out| out.away)
    }

    pub fn send(files: Vec<PathBuf>, window: &mut Window, cx: &mut App, then: impl FnOnce(bool, &mut App) + 'static) -> bool {
        let carry = cx.try_global::<Self>().filter(|out| !out.away).and_then(|out| out.carry.clone());
        let Some(landed) = carry.and_then(|carry| carry(files, window, cx)) else { return false };
        cx.default_global::<Self>().away = true;
        let source = window.window_handle();
        cx.spawn(async move |cx| {
            let landed = landed.await;
            let _ = source.update(cx, |_, window, cx| {
                cx.stop_active_drag(window);
                window.dispatch_event(FileDropEvent::Ended.to_platform_input(), cx);
            });
            cx.update(|cx| {
                cx.default_global::<Self>().away = false;
                then(landed, cx);
            });
        })
        .detach();
        true
    }
}

pub(crate) fn hand_over(payload: ExternalDragPayload, window: &mut Window, cx: &mut App, tell: impl Fn(&mut App) + 'static) -> Option<ExternalDragPayload> {
    if cx.try_global::<DragOut>().is_none_or(|out| out.carry.is_none()) {
        leave(window, cx, tell);
        return Some(payload);
    }
    let ExternalDragPayload::Files(paths) = &payload;
    let files = paths.entries().iter().map(|(path, _)| path.clone()).collect();
    DragOut::send(files, window, cx, move |landed, cx| {
        if landed {
            tell(cx);
        }
    });
    None
}

fn leave(window: &Window, cx: &mut App, tell: impl Fn(&mut App) + 'static) {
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

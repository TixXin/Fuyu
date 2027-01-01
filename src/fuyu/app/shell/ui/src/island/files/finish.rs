use std::rc::Rc;

use gpui::{
    Context, ExternalPaths, FileDropEvent, IntoElement, MouseButton, MouseUpEvent, Styled, Window,
    canvas,
};

use super::{Incoming, Island};
use crate::drag::is_beyond;

impl Island {
    pub(in crate::island) fn file_events(cx: &Context<Self>) -> impl IntoElement + use<> {
        let up = cx.listener(Self::files_let_go);
        let exit = cx.listener(|island, _: &FileDropEvent, window, cx| {
            island.end_window_drag(window, cx);
        });
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase.capture() {
                        up(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event: &FileDropEvent, phase, window, cx| {
                    if phase.capture()
                        && matches!(event, FileDropEvent::Exited | FileDropEvent::Ended)
                    {
                        exit(event, window, cx);
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    pub(in crate::island) fn check_file_window(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .files
            .incoming
            .as_ref()
            .is_some_and(|drag| drag.window != window.window_handle())
        {
            self.finish_files(window, cx);
        }
    }

    pub(super) fn track_files(
        &mut self,
        payload: *const ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = window.window_handle();
        if let Some(drag) = &self.files.incoming {
            if drag.window == owner && drag.payload == payload && drag.release.is_none() {
                return;
            }
            self.finish_files(window, cx);
        }
        if self.files.aside.is_some() {
            self.stops_standing_aside();
        }
        self.files.incoming = Some(Incoming {
            window: owner,
            payload,
            release: None,
            passing: false,
            _activation: cx.observe_window_activation(window, |island, window, cx| {
                if !window.is_window_active() {
                    island.end_window_drag(window, cx);
                }
            }),
            _visibility: cx.observe_window_visibility(window, |island, visibility, window, cx| {
                if !visibility.is_visible() {
                    island.end_window_drag(window, cx);
                }
            }),
        });
    }

    pub(super) fn current_drag(&self, window: &Window) -> Option<&Incoming> {
        self.files
            .incoming
            .as_ref()
            .filter(|drag| drag.window == window.window_handle() && self.file_window(window))
    }

    fn end_window_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.current_drag(window).is_some() {
            self.finish_files(window, cx);
        }
    }

    fn files_let_go(&mut self, up: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.current_drag(window) else {
            return;
        };
        if drag.release.is_some() {
            return;
        }
        let at = (f32::from(up.position.x), f32::from(up.position.y));
        if up.button != MouseButton::Left
            || !cx.has_active_drag()
            || is_beyond(up.position, window)
            || !self.covers(at)
        {
            self.finish_files(window, cx);
            return;
        }
        let Some(drag) = &mut self.files.incoming else {
            return;
        };
        let release = Rc::new(());
        drag.release = Some(release.clone());
        self.spot = Some((at.0.into(), at.1.into()));
        cx.defer_in(window, move |island, window, cx| {
            if island
                .current_drag(window)
                .and_then(|drag| drag.release.as_ref())
                .is_some_and(|pending| Rc::ptr_eq(pending, &release))
            {
                island.finish_files(window, cx);
            }
        });
    }

    pub(super) fn finish_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.files.incoming.take() else {
            return;
        };
        self.files.seen = false;
        if drag.passing {
            self.stops_standing_aside();
        }
        if drag.release.is_none() {
            if self.files.is_over() {
                self.restore_after_files(window, cx);
            } else if self.spot.is_some() {
                self.pointer_moved(None, window, cx);
            }
        } else if self.files.held.take().is_some() {
            self.pointer_moved(self.spot, window, cx);
            self.changed(window, cx);
        }
    }
}

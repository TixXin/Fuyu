use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use app_shell_core::place::Rect;
use app_shell_native::{Kind, Moment, Panel, Pixels};
use gpui::{
    AnyWindowHandle, AppContext, Bounds, Context, Render, Window, WindowBackgroundAppearance,
    WindowBounds, WindowKind, WindowOptions, point, px, size,
};

use super::{SideWing, Which};

pub struct Made {
    pub window: AnyWindowHandle,
    pub panel: Option<Panel>,
    turn: Rc<Cell<u64>>,
}

impl Made {
    pub(super) fn invalidate(&self) {
        self.turn.set(self.turn.get().wrapping_add(1));
    }

    pub(super) fn current(&self) -> impl Fn() -> bool + 'static + use<> {
        let (turn, at) = (self.turn.clone(), self.turn.get());
        move || turn.get() == at
    }
}

pub fn pixels(at: Rect) -> Pixels {
    Pixels::new(at.left, at.top, at.width, at.height)
}

fn options((width, height): (f64, f64)) -> WindowOptions {
    let bounds = Bounds::new(
        point(px(0.0), px(0.0)),
        size(px(width as f32), px(height as f32)),
    );
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        inactive_frame_interval: None,
        low_power_frame_interval: None,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    }
}

impl SideWing {
    pub(super) fn make<V: Render>(
        &mut self,
        which: Which,
        size: (f64, f64),
        view: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
        cx: &mut Context<Self>,
    ) {
        let (wing, app) = (cx.weak_entity(), cx.to_async());
        let needs_panel = self.needs_panel;
        let pane = self.pane_mut(which);
        let pending = Rc::downgrade(pane.making.insert(Rc::new(())));
        let kept = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&kept);
        let active = pending.clone();
        let opening = cx.open_window(options(size), move |window: &mut Window, cx| {
            let handle = window.window_handle();
            let turn = Rc::new(Cell::new(0));
            let (owner, events) = (wing.clone(), turn.clone());
            let told = Rc::new(move |moment: Moment| {
                let (wing, events, at) = (owner.clone(), events.clone(), events.get());
                app.spawn(async move |cx| {
                    drop(wing.update(cx, |wing, cx| {
                        if events.get() == at && wing.pane_mut(which).window() == Some(handle) {
                            wing.hear(which, moment, cx);
                        }
                    }));
                })
                .detach();
            });
            let closing = Rc::clone(&told);
            window.on_window_should_close(cx, move |_, _| {
                closing(Moment::AskedToClose);
                false
            });
            let panel = if needs_panel && active.upgrade().is_some() {
                Panel::adopt(window, Kind::Popup, told)
                    .inspect_err(|error| {
                        log::error!("nobody can look after the side wing: {error}")
                    })
                    .ok()
            } else {
                None
            };
            *slot.borrow_mut() = Some(Made {
                window: handle,
                panel,
                turn,
            });
            cx.new(|cx| {
                cx.on_release(move |_, cx| {
                    cx.defer(move |cx| {
                        drop(wing.update(cx, |wing, cx| {
                            if wing.pane_mut(which).window() == Some(handle) {
                                wing.failed(which, cx);
                            }
                        }));
                    });
                })
                .detach();
                view(window, cx)
            })
        });
        cx.spawn(async move |wing, cx| match opening.await {
            Ok(window) => {
                if pending.upgrade().is_none()
                    || !wing
                        .update(cx, |wing, cx| wing.ready(which, kept.take(), cx))
                        .unwrap_or(false)
                {
                    drop(window.update(cx, |_, window, _| window.remove_window()));
                }
            }
            Err(error) if pending.upgrade().is_some() => {
                log::error!("the side wing did not open: {error:#}");
                drop(wing.update(cx, |wing, cx| wing.failed(which, cx)));
            }
            Err(_) => {}
        })
        .detach();
    }

    fn ready(&mut self, which: Which, made: Option<Made>, cx: &mut Context<Self>) -> bool {
        let needs_panel = self.needs_panel;
        let pane = self.pane_mut(which);
        if pane.making.take().is_none() || pane.made.is_some() {
            return false;
        }
        let Some(made) = made.filter(|made| {
            cx.windows().contains(&made.window)
                && made.panel.as_ref().map_or(!needs_panel, Panel::alive)
        }) else {
            self.failed(which, cx);
            return false;
        };
        pane.made = Some(made);
        pane.at = None;
        self.sync(cx);
        true
    }
}

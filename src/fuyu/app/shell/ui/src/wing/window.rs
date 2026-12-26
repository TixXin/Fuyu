use std::{cell::RefCell, rc::Rc};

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
        let told = Rc::new(move |moment: Moment| {
            let wing = wing.clone();
            app.spawn(async move |cx| {
                drop(wing.update(cx, |wing, cx| wing.hear(which, moment, cx)));
            })
            .detach();
        });
        let kept: Rc<RefCell<Option<Panel>>> = Rc::default();
        let slot = Rc::clone(&kept);
        let opening = cx.open_window(options(size), move |window: &mut Window, cx| {
            let closing = Rc::clone(&told);
            window.on_window_should_close(cx, move |_, _| {
                closing(Moment::AskedToClose);
                false
            });
            let panel = Panel::adopt(window, Kind::Popup, told);
            *slot.borrow_mut() = panel
                .inspect_err(|error| log::error!("nobody can look after the side wing: {error}"))
                .ok();
            cx.new(|cx| view(window, cx))
        });
        self.pane_mut(which).making = true;
        cx.spawn(async move |wing, cx| {
            match opening.await {
                Ok(window) => {
                    let panel = kept.borrow_mut().take();
                    let made = Made {
                        window: window.into(),
                        panel,
                    };
                    if wing.update(cx, |wing, cx| wing.ready(which, made, cx)).is_err() {
                        drop(window.update(cx, |_, window, _| window.remove_window()));
                    }
                }
                Err(error) => {
                    log::error!("the side wing did not open: {error:#}");
                    drop(wing.update(cx, |wing, _| wing.pane_mut(which).making = false));
                }
            }
        })
        .detach();
    }
}

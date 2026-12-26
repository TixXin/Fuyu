use std::{cell::RefCell, rc::Rc};

use app_shell_core::place::Rect;
use app_shell_native::{Kind, Moment, Panel, Pixels, Told};
use gpui::{
    AppContext, Bounds, Context, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, point, px, size,
};

use super::{Popup, PopupSpec, sheet::Sheet};

pub struct Made {
    pub window: WindowHandle<Sheet>,
    pub panel: Option<Panel>,
}

pub fn pixels(at: Rect) -> Pixels {
    Pixels::new(at.left, at.top, at.width, at.height)
}

fn options(spec: &PopupSpec) -> WindowOptions {
    let bounds = Bounds::new(
        point(px(0.0), px(0.0)),
        size(px(spec.size.width), px(spec.size.height)),
    );
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        inactive_frame_interval: None,
        low_power_frame_interval: None,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    }
}

impl Popup {
    fn ears(cx: &mut Context<Self>) -> Told {
        let (popup, app) = (cx.weak_entity(), cx.to_async());
        Rc::new(move |moment: Moment| {
            let popup = popup.clone();
            app.spawn(async move |cx| {
                drop(popup.update(cx, |popup, cx| popup.hear(moment, cx)));
            })
            .detach();
        })
    }

    pub(super) fn make(&mut self, cx: &mut Context<Self>) {
        let (told, popup) = (Self::ears(cx), cx.weak_entity());
        let (host, name) = (Rc::clone(&self.host), self.spec.name.clone());
        let (barred, stays) = (self.fitted.is_none(), self.spec.stays);
        let kept: Rc<RefCell<Option<Panel>>> = Rc::default();
        let slot = Rc::clone(&kept);
        let opening = cx.open_window(options(&self.spec), move |window: &mut Window, cx| {
            let panel = Panel::adopt(window, Kind::Popup, told);
            *slot.borrow_mut() = panel
                .inspect_err(|error| log::error!("nobody can look after the pop-up: {error}"))
                .ok();
            cx.new(|cx| Sheet::new(popup, host, name, barred, stays, window, cx))
        });
        self.making = Some(cx.spawn(async move |popup, cx| {
            let made = opening.await;
            drop(popup.update(cx, |popup, cx| match made {
                Ok(window) => {
                    let panel = kept.borrow_mut().take();
                    popup.ready(Made { window, panel }, cx);
                }
                Err(error) => {
                    log::error!("the pop-up window did not open: {error:#}");
                    popup.failed(cx);
                }
            }));
        }));
    }
}

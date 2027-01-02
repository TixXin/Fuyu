use std::{cell::RefCell, rc::Rc};

use app_shell_core::place::Rect;
use app_shell_native::{Kind, Moment, Panel, Pixels, Told};
use gpui::{
    AppContext, Bounds, Context, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    TitlebarOptions, WindowKind, WindowOptions, point, px, size,
};

use super::{Popup, PopupSpec, sheet::Sheet};

pub struct Made {
    pub window: WindowHandle<Sheet>,
    pub panel: Option<Panel>,
}

pub fn pixels(at: Rect) -> Pixels {
    Pixels::new(at.left, at.top, at.width, at.height)
}

pub(crate) fn panel_kind(normal: bool) -> Kind {
    if normal { Kind::Normal } else { Kind::Popup }
}

fn options(spec: &PopupSpec, normal: bool, docked: bool) -> WindowOptions {
    let bounds = Bounds::new(
        point(px(0.0), px(0.0)),
        size(px(spec.size.width), px(spec.size.height)),
    );
    if normal {
        return WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(240.0), px(180.0))),
            titlebar: Some(TitlebarOptions {
                title: Some(spec.name.clone()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            show: false,
            focus: false,
            is_resizable: true,
            is_movable: true,
            is_minimizable: true,
            ..WindowOptions::default()
        };
    }
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        window_min_size: docked.then(|| size(px(1.0), px(1.0))),
        is_movable: !docked,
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
        let normal = self.style.is_some_and(|style| style.normal);
        let kind = panel_kind(normal);
        let docked = self.is_edge();
        let edge_handle = self.edge_handle();
        let (barred, stays) = (self.fitted.is_none() && !normal && !docked, self.spec.stays);
        let resizable = barred && self.style.is_some();
        let kept: Rc<RefCell<Option<Panel>>> = Rc::default();
        let slot = Rc::clone(&kept);
        let opening = cx.open_window(options(&self.spec, normal, docked), move |window: &mut Window, cx| {
            window.set_window_title(&name);
            let panel = Panel::adopt(window, kind, told);
            *slot.borrow_mut() = panel
                .inspect_err(|error| log::error!("nobody can look after the pop-up: {error}"))
                .ok();
            cx.new(|cx| {
                let mut sheet = Sheet::new(popup, host, name, barred, stays, window, cx);
                sheet.docked = docked;
                if let Some(side) = edge_handle {
                    sheet.enable_edge_drag(side, window, cx);
                }
                sheet.resizable = resizable;
                sheet
            })
        });
        self.making = true;
        cx.spawn(async move |popup, cx| {
            match opening.await {
                Ok(window) => {
                    let panel = kept.borrow_mut().take();
                    if popup.update(cx, |popup, cx| popup.ready(Made { window, panel }, cx)).is_err() {
                        drop(window.update(cx, |_, window, _| window.remove_window()));
                    }
                }
                Err(error) => {
                    log::error!("the pop-up window did not open: {error:#}");
                    drop(popup.update(cx, |popup, cx| popup.failed(cx)));
                }
            }
        })
        .detach();
    }
}

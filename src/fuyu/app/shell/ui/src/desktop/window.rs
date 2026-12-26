use std::{cell::RefCell, rc::Rc};

use app_shell_native::{Kind, Moment, Panel, Told};
use gpui::{
    AppContext, Bounds, Context, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, point, px, size,
};

use super::{
    Desktop,
    sheet::{Sheet, Shown},
};

pub(super) struct Made {
    pub(super) window: WindowHandle<Sheet>,
    pub(super) panel: Option<Panel>,
}

fn options(shown: &Shown) -> WindowOptions {
    let (width, height) = (shown.frame.width as f32, shown.frame.height as f32);
    let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(width), px(height)));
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

impl Desktop {
    fn ears(id: &str, cx: &Context<Self>) -> Told {
        let (desktop, app, id) = (cx.weak_entity(), cx.to_async(), id.to_owned());
        Rc::new(move |moment: Moment| {
            let (desktop, id) = (desktop.clone(), id.clone());
            app.spawn(async move |cx| {
                drop(desktop.update(cx, |desktop, cx| desktop.hear(&id, moment, cx)));
            })
            .detach();
        })
    }

    pub(super) fn make(&self, id: &str, shown: Shown, cx: &mut Context<Self>) -> gpui::Task<()> {
        let (desktop, host) = (cx.weak_entity(), Rc::clone(&self.host));
        let (told, id) = (Self::ears(id, cx), id.to_owned());
        let kept: Rc<RefCell<Option<Panel>>> = Rc::default();
        let slot = Rc::clone(&kept);
        let opening = cx.open_window(options(&shown), move |window: &mut Window, cx| {
            let panel = Panel::adopt(window, Kind::Desktop, told);
            *slot.borrow_mut() = panel
                .inspect_err(|error| log::error!("nobody can look after the widget: {error}"))
                .ok();
            cx.new(|_| Sheet::new(desktop, host, shown))
        });
        cx.spawn(async move |desktop, cx| {
            let made = opening.await;
            drop(desktop.update(cx, |desktop, cx| match made {
                Ok(window) => {
                    let panel = kept.borrow_mut().take();
                    desktop.ready(&id, Made { window, panel }, cx);
                }
                Err(error) => log::error!("a widget did not open on the desktop: {error:#}"),
            }));
        })
    }
}

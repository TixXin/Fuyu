use std::{cell::RefCell, rc::Rc};

use app_shell_core::place::Rect;
use app_shell_native::{Kind, Panel, Pixels};
use gpui::{
    AppContext, Bounds, Context, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, point, px, size,
};

use super::{Strip, sheet::Sheet};

const TALL: f32 = 48.0;

pub struct Made {
    pub window: WindowHandle<Sheet>,
    pub panel: Option<Panel>,
}

pub fn pixels(at: Rect) -> Pixels {
    Pixels::new(at.left, at.top, at.width, at.height)
}

fn options(width: f64) -> WindowOptions {
    let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(width as f32), px(TALL)));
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

impl Strip {
    pub(super) fn make_slot(&mut self, screen: Rect, cx: &mut Context<Self>) {
        let Some(slot) = self.slots.get_mut(&screen) else { return };
        let (host, name, light) = (
            Rc::clone(&self.host),
            self.spec.name.clone(),
            slot.seat.light,
        );
        let kept: Rc<RefCell<Option<Panel>>> = Rc::default();
        let handle = Rc::clone(&kept);
        let opening = cx.open_window(options(self.spec.width), move |window: &mut Window, cx| {
            window.set_window_title(&name);
            let panel = Panel::adopt(window, Kind::Taskbar, Rc::new(|_| {}));
            *handle.borrow_mut() = panel
                .inspect_err(|error| log::error!("nobody can look after the strip: {error}"))
                .ok();
            cx.new(|_| Sheet::new(host, name, light))
        });
        let opening_now = Rc::downgrade(slot.making.insert(Rc::new(())));
        cx.spawn(async move |strip, cx| {
            match opening.await {
                Ok(window) => {
                    let panel = kept.borrow_mut().take();
                    if opening_now.upgrade().is_none()
                        || strip
                            .update(cx, |strip, cx| {
                                strip.ready_slot(screen, Made { window, panel }, cx)
                            })
                            .is_err()
                    {
                        drop(window.update(cx, |_, window, _| window.remove_window()));
                    }
                }
                Err(error) if opening_now.upgrade().is_some() => {
                    log::error!("the taskbar strip did not open: {error:#}");
                    drop(strip.update(cx, |strip, cx| strip.failed_slot(screen, cx)));
                }
                Err(_) => {}
            }
        })
        .detach();
    }
}

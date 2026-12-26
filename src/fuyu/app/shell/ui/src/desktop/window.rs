use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use app_shell_native::{Kind, Moment, Panel, Told};
use gpui::{
    AppContext, Bounds, Context, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, point, px, size,
};

use super::{
    Desktop, DesktopHost,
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
    pub(super) fn make(
        id: &str,
        shown: Shown,
        host: Rc<dyn DesktopHost>,
        needs_panel: bool,
        pending: Weak<()>,
        cx: &mut Context<Self>,
    ) {
        let (desktop, app) = (cx.weak_entity(), cx.to_async());
        let (id, card) = (id.to_owned(), id.to_owned());
        let kept = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&kept);
        let active = pending.clone();
        let opening = cx.open_window(options(&shown), move |window: &mut Window, cx| {
            let handle = window.window_handle();
            if needs_panel && active.upgrade().is_some() {
                let (owner, key) = (desktop.clone(), card.clone());
                let told: Told = Rc::new(move |moment: Moment| {
                    let (owner, key) = (owner.clone(), key.clone());
                    app.spawn(async move |cx| {
                        drop(owner.update(cx, |desktop, cx| {
                            if desktop
                                .seats
                                .get(&key)
                                .is_some_and(|seat| seat.owns(handle))
                            {
                                desktop.hear(&key, moment, cx);
                            }
                        }));
                    })
                    .detach();
                });
                *slot.borrow_mut() = Panel::adopt(window, Kind::Desktop, told)
                    .inspect_err(|error| log::error!("nobody can look after the widget: {error}"))
                    .ok();
            }
            cx.new(|cx| {
                let owner = desktop.clone();
                cx.on_release(move |_, cx| {
                    cx.defer(move |cx| {
                        drop(owner.update(cx, |desktop, cx| {
                            if desktop
                                .seats
                                .get(&card)
                                .is_some_and(|seat| seat.owns(handle))
                            {
                                desktop.failed(&card, cx);
                            }
                        }));
                    });
                })
                .detach();
                if active.upgrade().is_none() || (needs_panel && slot.borrow().is_none()) {
                    let placeholder = Shown {
                        kind: None,
                        ..shown
                    };
                    Sheet::new(gpui::WeakEntity::new_invalid(), host, placeholder)
                } else {
                    Sheet::new(desktop, host, shown)
                }
            })
        });
        cx.spawn(async move |desktop, cx| match opening.await {
            Ok(window) => {
                let made = Made {
                    window,
                    panel: kept.take(),
                };
                if pending.upgrade().is_none()
                    || !desktop
                        .update(cx, |desktop, cx| desktop.ready(&id, made, cx))
                        .unwrap_or(false)
                {
                    drop(window.update(cx, |_, window, _| window.remove_window()));
                }
            }
            Err(error) if pending.upgrade().is_some() => {
                log::error!("a widget did not open on the desktop: {error:#}");
                drop(desktop.update(cx, |desktop, cx| desktop.failed(&id, cx)));
            }
            Err(_) => {}
        })
        .detach();
    }
}

use std::{cell::RefCell, rc::Rc};

use app_kit::{
    Theme,
    screen_pick::{PickSession, PickSpec, ScreenPick},
    stage,
};
use app_shell_core::place::Rect;
use app_shell_native::{Kind, Moment, Panel, Told};
use gpui::{
    App, AppContext, Bounds, Context, DisplayId, Entity, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Styled, Task, WeakEntity, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, div,
};

use super::{CoverScreen, Covers, remove};

pub struct Sheet {
    covers: WeakEntity<Covers>,
    screen: u64,
    pub pick: Entity<ScreenPick>,
}

impl Sheet {
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.pick.focus_handle(cx), cx);
    }
}

impl Render for Sheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sheet = div()
            .size_full()
            .capture_any_mouse_down(cx.listener(|sheet, _, _, cx| {
                let screen = sheet.screen;
                drop(
                    sheet
                        .covers
                        .update(cx, |covers, cx| covers.touched(screen, cx)),
                );
            }))
            .child(self.pick.clone());
        stage(Theme::of(cx), sheet)
    }
}

pub struct Made {
    pub window: WindowHandle<Sheet>,
    pub panel: Option<Panel>,
}

pub fn same_place(area: Rect, bounds: Bounds<f64>) -> bool {
    if bounds.size.width <= 0.0 {
        return false;
    }
    let scale = f64::from(area.width) / bounds.size.width;
    let near = |place: f64, wanted: i32| (place * scale - f64::from(wanted)).abs() < 1.5;
    near(bounds.origin.x, area.left)
        && near(bounds.origin.y, area.top)
        && near(bounds.size.height, area.height)
}

fn display(area: Rect, cx: &App) -> Option<(DisplayId, Bounds<gpui::Pixels>)> {
    let displays = cx.displays();
    let found = displays
        .iter()
        .find(|display| same_place(area, display.bounds().map(f64::from)))?;
    Some((found.id(), found.bounds()))
}

fn options(area: Rect, cx: &App) -> Option<WindowOptions> {
    let (display, bounds) = display(area, cx)?;
    let window_bounds = if cfg!(target_os = "macos") {
        WindowBounds::Windowed(bounds)
    } else {
        WindowBounds::Fullscreen(bounds)
    };
    Some(WindowOptions {
        window_bounds: Some(window_bounds),
        display_id: Some(display),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Opaque,
        inactive_frame_interval: None,
        ..WindowOptions::default()
    })
}

fn ears(screen: u64, cx: &mut Context<Covers>) -> Told {
    let (covers, app) = (cx.weak_entity(), cx.to_async());
    Rc::new(move |moment: Moment| {
        let covers = covers.clone();
        app.spawn(async move |cx| {
            drop(covers.update(cx, |covers, cx| covers.hear(screen, moment, cx)));
        })
        .detach();
    })
}

pub fn make(
    screen: CoverScreen,
    spec: PickSpec,
    session: Entity<PickSession>,
    cx: &mut Context<Covers>,
) -> Option<Task<()>> {
    let id = screen.shot.id;
    let Some(options) = options(screen.area, cx) else {
        log::error!("no screen covers {:?}", screen.area);
        return None;
    };
    let (told, covers) = (ears(id, cx), cx.weak_entity());
    let kept: Rc<RefCell<Option<Panel>>> = Rc::default();
    let slot = Rc::clone(&kept);
    let opening = cx.open_window(options, move |window: &mut Window, cx| {
        let panel = Panel::adopt(window, Kind::Popup, told);
        *slot.borrow_mut() = panel
            .inspect_err(|error| log::error!("nobody can look after the cover: {error}"))
            .ok();
        let closing = covers.clone();
        window.on_window_should_close(cx, move |_, cx| {
            drop(closing.update(cx, |covers, cx| covers.cancel(cx)));
            false
        });
        let pick = cx.new(|cx| ScreenPick::new(screen.shot, spec, session, window, cx));
        cx.new(|_| Sheet {
            covers,
            screen: id,
            pick,
        })
    });
    Some(cx.spawn(async move |covers, cx| {
        let made = opening.await;
        match made {
            Ok(window) => {
                let panel = kept.borrow_mut().take();
                let made = Made { window, panel };
                if let Some(covers) = covers.upgrade() {
                    covers.update(cx, |covers, cx| covers.ready(id, made, cx));
                } else {
                    cx.update(|cx| remove(&made, cx));
                }
            }
            Err(error) => {
                log::error!("a cover did not open: {error:#}");
                drop(covers.update(cx, |covers, cx| covers.failed(id, cx)));
            }
        }
    }))
}

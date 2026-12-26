use std::{rc::Rc, sync::Arc};

use app_shell_core::{desktop::ground::Ground, place::Rect};
use app_shell_native::{Desk, Pixels, Point, Row, context_menu, cursor, desks};
use gpui::{App, Window};

pub type Desks = Arc<dyn Fn() -> Vec<Desk> + Send + Sync>;
pub type Menu = Rc<dyn Fn(Vec<Row>, &mut Window, &mut App)>;

#[derive(Clone)]
pub struct Eyes {
    pub cursor: Rc<dyn Fn() -> Option<Point>>,
    pub desks: Desks,
    pub menu: Menu,
    pub points: bool,
}

fn pop_up(rows: Vec<Row>, window: &mut Window, cx: &mut App) {
    let handle = window.window_handle();
    cx.spawn(async move |cx| {
        let opens = handle.update(cx, |_, window, _| context_menu(&rows, window));
        match opens {
            Ok(Ok(Some(open))) => _ = open(),
            Ok(Err(error)) => log::warn!("the menu of a desktop widget did not open: {error}"),
            _ => {}
        }
    })
    .detach();
}

impl Default for Eyes {
    fn default() -> Self {
        Self {
            cursor: Rc::new(cursor),
            desks: Arc::new(desks),
            menu: Rc::new(pop_up),
            points: cfg!(target_os = "macos"),
        }
    }
}

const fn rect(area: &Pixels) -> Rect {
    Rect::new(
        area.left,
        area.top,
        area.right - area.left,
        area.bottom - area.top,
    )
}

pub(super) fn pixels(at: Rect) -> Pixels {
    Pixels::new(at.left, at.top, at.width, at.height)
}

pub(super) fn ground(desk: &Desk, points: bool) -> Ground {
    let screen = &desk.screen;
    Ground {
        id: screen.id.clone(),
        area: rect(&screen.area),
        work: rect(&screen.work),
        unit: if points { 1.0 } else { f64::from(screen.scale) },
        primary: screen.primary,
    }
}

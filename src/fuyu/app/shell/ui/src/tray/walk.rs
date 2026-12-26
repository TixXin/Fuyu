use std::{cell::RefCell, collections::HashMap, rc::Rc};

use app_shell_core::{place::Area, tray::neighbours};
use gpui::{
    App, Bounds, Context, FocusHandle, IntoElement, Keystroke, Pixels, ScrollHandle, SharedString,
    Styled, Window, canvas, point, px,
};

struct Spot {
    handle: FocusHandle,
    area: Area,
}

pub struct Walk {
    pub scroll: ScrollHandle,
    pub root: FocusHandle,
    kept: HashMap<SharedString, FocusHandle>,
    drawn: HashMap<SharedString, FocusHandle>,
    spots: Rc<RefCell<Vec<Spot>>>,
    followed: Rc<RefCell<SharedString>>,
}

fn area(bounds: Bounds<Pixels>) -> Area {
    Area::new(
        f64::from(bounds.left()),
        f64::from(bounds.top()),
        f64::from(bounds.size.width),
        f64::from(bounds.size.height),
    )
}

fn reveal(scroll: &ScrollHandle, bounds: Bounds<Pixels>) -> bool {
    let (seen, at) = (scroll.bounds(), scroll.offset());
    let over = (seen.top() - bounds.top()).max(px(0.0));
    let under = (bounds.bottom() - seen.bottom()).max(px(0.0));
    let moves = over - under;
    if moves != px(0.0) {
        scroll.set_offset(point(at.x, at.y + moves));
    }
    moves != px(0.0)
}

impl Walk {
    pub fn new(cx: &mut App) -> Self {
        Self {
            scroll: ScrollHandle::new(),
            root: cx.focus_handle(),
            kept: HashMap::new(),
            drawn: HashMap::new(),
            spots: Rc::default(),
            followed: Rc::default(),
        }
    }

    pub fn redraw(&mut self) {
        self.kept = std::mem::take(&mut self.drawn);
        self.spots.borrow_mut().clear();
    }

    pub fn handle<T>(&mut self, id: &SharedString, cx: &mut Context<T>) -> FocusHandle {
        let kept = self.kept.remove(id);
        let handle = kept.unwrap_or_else(|| cx.focus_handle().tab_stop(true));
        self.drawn.insert(id.clone(), handle.clone());
        handle
    }

    pub fn mark(&self, id: SharedString, handle: FocusHandle) -> impl IntoElement + use<> {
        let (spots, followed) = (Rc::clone(&self.spots), Rc::clone(&self.followed));
        let scroll = self.scroll.clone();
        canvas(
            move |bounds, window, cx| {
                let focused = handle.is_focused(window) && window.last_input_was_keyboard();
                if focused && *followed.borrow() != id {
                    *followed.borrow_mut() = id;
                    if reveal(&scroll, bounds) {
                        window.defer(cx, |window, _| window.refresh());
                    }
                }
                spots.borrow_mut().push(Spot {
                    handle,
                    area: area(bounds),
                });
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    pub fn begin(&self, window: &mut Window, cx: &mut App) {
        self.scroll.set_offset(point(px(0.0), px(0.0)));
        self.followed.take();
        self.go(0, window, cx);
    }

    fn go(&self, at: usize, window: &mut Window, cx: &mut App) {
        let handle = self.spots.borrow().get(at).map(|spot| spot.handle.clone());
        if let Some(handle) = handle {
            window.focus(&handle, cx);
        }
    }

    pub fn step(&self, stroke: &Keystroke, window: &mut Window, cx: &mut App) -> bool {
        if stroke.modifiers.modified() {
            return false;
        }
        let spots = self.spots.borrow();
        let areas: Vec<Area> = spots.iter().map(|spot| spot.area).collect();
        let here = spots.iter().position(|spot| spot.handle.is_focused(window));
        drop(spots);
        let inside = self.root.contains_focused(window, cx) && !self.root.is_focused(window);
        if areas.is_empty() || (here.is_none() && inside) {
            return false;
        }
        let last = areas.len() - 1;
        let next = match (stroke.key.as_str(), here) {
            ("home", _) | ("right" | "down", None) => 0,
            ("end", _) | ("left" | "up", None) => last,
            ("right", Some(at)) => (at + 1) % areas.len(),
            ("left", Some(at)) => at.checked_sub(1).unwrap_or(last),
            (key @ ("down" | "up"), Some(at)) => {
                let near = neighbours(&areas, at, key == "down");
                near.first().copied().unwrap_or(at)
            }
            _ => return false,
        };
        self.go(next, window, cx);
        true
    }
}

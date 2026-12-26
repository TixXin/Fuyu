use app_kit::DragOut;
use gpui::{
    App, Context, MouseButton, MouseMoveEvent, Pixels, PlatformInput, Point, Window, point, px,
};

use super::Island;

const OUT_OF_THE_WINDOW: Point<Pixels> = point(px(-1.0), px(-1.0));

impl Island {
    pub(super) fn carried(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let outside = !self.pointer_is_inside();
        let was_outside = std::mem::replace(&mut self.files.outside, outside);
        if DragOut::is_on(cx) {
            self.makes_way_beside(outside, window, cx);
        } else if outside && !was_outside {
            Self::hand_to_the_system(window, cx);
        }
    }

    pub(super) fn makes_way_beside(
        &mut self,
        outside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !outside {
            if self.files.beside {
                self.stops_standing_aside();
            }
        } else if !self.files.stands_aside() {
            self.files.beside = true;
            self.stand_aside(window, cx);
        }
    }

    fn hand_to_the_system(window: &mut Window, cx: &mut Context<Self>) {
        let at = window.mouse_position();
        let island = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            carry_to(OUT_OF_THE_WINDOW, window, cx);
            if DragOut::is_on(cx) {
                drop(island.update(cx, |island, cx| {
                    island.makes_way_beside(true, window, cx);
                }));
            } else {
                carry_to(at, window, cx);
            }
        });
    }
}

fn carry_to(position: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let moved = MouseMoveEvent {
        position,
        pressed_button: Some(MouseButton::Left),
        modifiers: window.modifiers(),
    };
    window.dispatch_event(PlatformInput::MouseMove(moved), cx);
}

use gpui::{DispatchPhase, HitboxBehavior, IntoElement, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, Styled, canvas};

use super::super::{FreshSettings, pages};

impl FreshSettings {
    pub(super) fn stage_listens(&self) -> bool {
        self.stage.acting.is_none() && !matches!(self.at.as_ref(), pages::HOME | pages::BAR | pages::OPEN_PANEL)
    }

    pub(super) fn pointer_watch(&self) -> Option<impl IntoElement + use<>> {
        let island = self.stage.island.clone().filter(|_| self.stage_listens())?;
        Some(canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                let (moved, pressed, left) = (island.clone(), island.clone(), island);
                let over = hitbox.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        let at = over.is_hovered(window).then_some(event.position);
                        moved.update(cx, |island, cx| island.point_picture(at, window, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble && event.button == MouseButton::Left && hitbox.is_hovered(window) {
                        pressed.update(cx, |island, cx| island.press_picture(event.position, window, cx));
                    }
                });
                window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        left.update(cx, |island, cx| island.point_picture(None, window, cx));
                    }
                });
            },
        ).absolute().inset_0())
    }
}

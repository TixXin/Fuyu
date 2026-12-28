use app_shell_core::{
    bar::gestures::{BarGestures, Gesture, WheelGesture},
    open::session::OpenedBy,
};
use gpui::{ClickEvent, Context, ScrollEvent, Task, Window};

use super::{Face, Island, now};

#[derive(Default)]
pub(super) struct Gestures {
    wheel: WheelGesture,
    first_click: Option<Task<()>>,
}

fn is_bound(gesture: &Gesture) -> bool {
    *gesture != Gesture::Nothing
}

impl Island {
    fn bar_gestures(&self) -> Option<&BarGestures> {
        (self.face == Face::Bar).then_some(&self.settings.gestures)
    }

    fn run_gesture(&mut self, gesture: &Gesture, window: &mut Window, cx: &mut Context<Self>) {
        match gesture {
            Gesture::Nothing => {}
            Gesture::Toggle if !self.locked_shut() => self.toggle(OpenedBy::Click, window, cx),
            Gesture::Toggle => {}
            _ => self.host.bar_gesture(gesture, cx),
        }
    }

    pub(crate) fn forget_click(&mut self) {
        self.gestures.first_click = None;
    }

    pub(crate) fn was_dragged(&self, click: &ClickEvent) -> bool {
        self.put.was_dragged() && !click.is_keyboard()
    }

    pub(super) fn island_clicked(
        &mut self,
        click: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.was_dragged(click) {
            return;
        }
        let double = self.bar_gestures().map(|bound| bound.double_click.clone());
        let Some(double) = double.filter(|bound| is_bound(bound) && !click.is_keyboard()) else {
            return self.bar_clicked(window, cx);
        };
        if click.click_count() > 1 {
            if self.gestures.first_click.take().is_some() {
                self.run_gesture(&double, window, cx);
            }
            return;
        }
        let gap = Self::theme(cx).motion.press_gap;
        let waiting = cx.spawn_in(window, async move |island, cx| {
            cx.background_executor().timer(gap).await;
            let opened = island.update_in(cx, |island, window, cx| {
                island.gestures.first_click = None;
                island.bar_clicked(window, cx);
            });
            drop(opened);
        });
        self.gestures.first_click = Some(waiting);
    }

    pub(super) fn island_aux_clicked(
        &mut self,
        click: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let middle = self.bar_gestures().map(|bound| bound.middle_click.clone());
        if let Some(middle) = middle.filter(|_| click.is_middle_click()) {
            self.run_gesture(&middle, window, cx);
        }
    }

    pub(super) fn bar_scrolled(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let moved = event.delta.pixel_delta(window.line_height());
        let turned = (self.face == Face::Bar).then(|| {
            let down = -f64::from(f32::from(moved.y));
            let bound = &self.settings.gestures;
            self.gestures.wheel.turned(down, bound, now(cx)).cloned()
        });
        if let Some(gesture) = turned.flatten() {
            self.run_gesture(&gesture, window, cx);
        }
    }
}

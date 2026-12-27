use app_kit::{Motion, Theme};
use app_shell_native::Glide;
use gpui::{App, Bounds, Context, Pixels, PowerMode, Task, ThermalState, Window};

use super::FreshSettings;

pub(in crate::fresh) struct Heading {
    to: Bounds<Pixels>,
    _arrival: Task<()>,
}

fn draws_every_frame(cx: &App) -> bool {
    cx.power_mode() != PowerMode::LowPower && !matches!(cx.thermal_state(), ThermalState::Serious | ThermalState::Critical)
}

impl FreshSettings {
    pub(super) fn stands(&self, window: &Window) -> Bounds<Pixels> {
        self.heading.as_ref().map_or_else(|| window.bounds(), |heading| heading.to)
    }

    pub(super) fn glide_to(&mut self, to: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let (from, motion) = (window.bounds(), Theme::of(cx).motion);
        let way = |from: Pixels, to: Pixels| f64::from(f32::from(to - from));
        let by = Glide {
            left: way(from.left(), to.left()),
            top: way(from.top(), to.top()),
            right: way(from.right(), to.right()),
            bottom: way(from.bottom(), to.bottom()),
            length: motion.travel,
            curve: Motion::TRAVEL,
        };
        let glides = !cx.reduce_motion() && draws_every_frame(cx);
        let Some(start) = glides.then(|| app_shell_native::glide(window, by)).flatten() else {
            self.heading = None;
            window.set_bounds(to, None);
            return;
        };
        let _arrival = cx.spawn_in(window, async move |this, cx| {
            start();
            cx.background_executor().timer(motion.travel + motion.echo).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.heading = None;
                this.sized(window, cx);
            });
        });
        self.heading = Some(Heading { to, _arrival });
    }
}

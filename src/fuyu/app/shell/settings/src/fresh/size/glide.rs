use app_kit::{Motion, Theme, side_shell::SideShell};
use app_shell_native::{Edges, Glider, Pace, Still};
use gpui::{App, Bounds, Context, Pixels, Task, Window};

use super::FreshSettings;

pub(in crate::fresh) struct Heading {
    to: Bounds<Pixels>,
    screen: Option<String>,
    _way: Task<()>,
}

impl Heading {
    pub(in crate::fresh) fn to(&self) -> Bounds<Pixels> {
        self.to
    }

    pub(in crate::fresh) fn screen(&self) -> Option<&str> {
        self.screen.as_deref()
    }
}

fn edges(from: Bounds<Pixels>, to: Bounds<Pixels>) -> Edges {
    let way = |from: Pixels, to: Pixels| f64::from(f32::from(to - from));
    Edges {
        left: way(from.left(), to.left()),
        top: way(from.top(), to.top()),
        right: way(from.right(), to.right()),
        bottom: way(from.bottom(), to.bottom()),
    }
}

impl FreshSettings {
    fn still(&self, wide: Pixels, window: &Window, cx: &App) -> Still {
        let (top, left, right) = SideShell::still(self.sides.read(cx), wide, window, cx);
        let [top, left, right] = [top, left, right].map(|side| f64::from(f32::from(side)));
        Still { top, left, right }
    }

    pub(super) fn stands(&self, window: &Window) -> Bounds<Pixels> {
        self.heading.as_ref().map_or_else(|| window.bounds(), |heading| heading.to)
    }

    pub(super) fn glide_to(&mut self, to: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.glider.is_none() && !cx.reduce_motion() {
            self.glider = Glider::of(window);
        }
        let glider = self.glider.clone().filter(|_| !cx.reduce_motion());
        let way = glider.and_then(|glider| Some((glider.place(edges(window.bounds(), to))?, glider)));
        let Some((place, glider)) = way else {
            self.heading = None;
            window.set_bounds(to, None);
            return;
        };
        let motion = Theme::of(cx).motion;
        let screen = window.display(cx).as_ref().and_then(super::name);
        let still = [window.bounds().size.width, to.size.width].map(|wide| self.still(wide, window, cx));
        let pace = Pace { length: motion.travel, curve: Motion::TRAVEL };
        let _way = cx.spawn_in(window, async move |this, cx| {
            let clock = cx.background_executor().clone();
            let mut glides = glider.cover(still[0]);
            if glides {
                clock.timer(motion.frame).await;
                glides = glider.go(place, pace, still[1]);
            }
            if glides {
                clock.timer(motion.travel + motion.frame).await;
                glider.land();
                clock.timer(motion.frame).await;
                glider.fade(motion.base);
                clock.timer(motion.base + motion.frame).await;
                glider.clear();
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.heading = None;
                if glides { this.sized(window, cx) } else { window.set_bounds(to, None) }
            });
        });
        self.heading = Some(Heading { to, screen, _way });
    }
}

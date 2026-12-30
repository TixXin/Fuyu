use std::time::Duration;

use app_kit::{Motion, Theme, side_shell::SideShell};
use app_shell_native::{Edges, Glider, Pace, Still};
use futures::{channel::oneshot, future::select};
use gpui::{App, AsyncWindowContext, Bounds, Context, Pixels, Task, Window};

use super::{FreshSettings, Spot};
use crate::fresh::try_update::TryUpdate;

const FRAMES: usize = 2;

struct Cover(Option<Glider>);

impl Cover {
    fn hand_over(&mut self) {
        self.0 = None;
    }
}

impl Drop for Cover {
    fn drop(&mut self) {
        if let Some(glider) = &self.0 {
            glider.clear();
        }
    }
}

pub(in crate::fresh) struct Heading {
    to: Bounds<Pixels>,
    spot: Option<Spot>,
    cover: Cover,
    _way: Task<()>,
}

impl Heading {
    pub(in crate::fresh) fn to(&self) -> Bounds<Pixels> {
        self.to
    }

    pub(in crate::fresh) fn spot(&self) -> Option<&Spot> {
        self.spot.as_ref()
    }
}

async fn drawn(most: Duration, cx: &mut AsyncWindowContext) {
    for _ in 0..FRAMES {
        let (sent, frame) = oneshot::channel();
        cx.on_next_frame(move |_, _| {
            let _ = sent.send(());
        });
        let late = cx.background_executor().timer(most);
        select(frame, late).await;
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
        let quiet = self.quiet_preview(cx);
        if self.glider.is_none() && !quiet {
            self.glider = Glider::of(window);
        }
        let glider = self.glider.clone().filter(|_| !quiet);
        let way = glider.and_then(|glider| Some((glider.place(edges(window.bounds(), to))?, glider)));
        let Some((place, glider)) = way else {
            self.heading = None;
            window.set_bounds(to, None);
            return;
        };
        let motion = Theme::of(cx).motion;
        let spot = window.display(cx).and_then(|display| Spot::on(&display, to));
        let still = [window.bounds().size.width, to.size.width].map(|wide| self.still(wide, window, cx));
        let pace = Pace { length: motion.travel, curve: Motion::TRAVEL };
        let _way = cx.spawn_in(window, async move |this, cx| {
            let clock = cx.background_executor().clone();
            let mut glides = glider.cover(still[0]);
            if glides {
                drawn(motion.base, cx).await;
                glides = glider.is_free() && glider.go(place, pace, still[1]);
            }
            if glides {
                clock.timer(motion.travel).await;
                drawn(motion.base, cx).await;
            }
            if glides && glider.is_free() {
                glider.land();
                drawn(motion.base, cx).await;
                glider.fade(motion.base);
                clock.timer(motion.base).await;
                drawn(motion.base, cx).await;
            }
            let stays = glides || !glider.is_free();
            this.try_update_in(cx, |this, window, cx| {
                this.heading = None;
                if stays { this.sized(window, cx) } else { window.set_bounds(to, None) }
            });
        });
        if let Some(before) = &mut self.heading {
            before.cover.hand_over();
        }
        self.heading = Some(Heading { to, spot, cover: Cover(self.glider.clone()), _way });
    }
}

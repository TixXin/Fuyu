use std::{cell::RefCell, rc::Rc};
use app_kit::{Look, Theme};
mod glaze;

use app_kit::Motion;
use app_shell_core::{
    arbiter::lane::Lane,
    open::dim::{Quiet, SeeThrough},
    settings::Material,
};
use gpui::{Context, Window};

use super::{Face, Island, now};

pub use glaze::{Backing, material_picture};

#[derive(Clone, Copy, Debug)]
struct Fade {
    from: f64,
    to: f64,
    since: f64,
    lasts: f64,
}

impl Fade {
    fn at(&self, now: f64) -> f64 {
        let done = ((now - self.since) / self.lasts.max(1.0)).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * done
    }

    fn is_done(&self, now: f64) -> bool {
        now - self.since >= self.lasts
    }
}

#[derive(Default)]
pub(super) struct Dim {
    look: SeeThrough,
    closed_theme: Option<Rc<Theme>>,
    peek_theme: Option<Rc<Theme>>,
    quiet: Quiet,
    fade: Option<Fade>,
    shown: Option<f64>,
    asked: Option<f64>,
    glaze: glaze::Glaze,
    on_glass: RefCell<[Option<OnGlass>; 2]>,
}

struct OnGlass {
    from: Rc<Theme>,
    made: Rc<Theme>,
}

impl Dim {
    fn on_glass(&self, side: usize, material: Material, theme: Rc<Theme>) -> Rc<Theme> {
        if material != Material::Liquid || theme.look == Look::Dark {
            return theme;
        }
        let mut kept = self.on_glass.borrow_mut();
        if let Some(kept) = kept[side].as_ref().filter(|kept| Rc::ptr_eq(&kept.from, &theme)) {
            return Rc::clone(&kept.made);
        }
        let made = theme.on_glass().map_or_else(|| Rc::clone(&theme), Rc::new);
        kept[side] = Some(OnGlass { from: theme, made: Rc::clone(&made) });
        made
    }

    pub fn is_fading(&self) -> bool {
        self.fade.is_some()
    }

    pub fn due_at(&self, now: f64) -> Option<f64> {
        self.quiet.due_at(now)
    }

    pub fn step(&mut self, still: bool, motion: &Motion, now: f64) -> f64 {
        let wanted = self.look.opacity(self.quiet.is_long(now));
        let shown = self.fade.map_or(self.shown, |fade| Some(fade.at(now)));
        let heading = self.fade.map(|fade| fade.to).or(self.shown);
        if let Some(from) = shown.filter(|_| !still && heading != Some(wanted)) {
            let lasts = if wanted < from { motion.medium } else { motion.fast };
            self.fade = Some(Fade {
                from,
                to: wanted,
                since: now,
                lasts: lasts.as_secs_f64() * 1e3,
            });
        }
        self.fade = self.fade.filter(|fade| !still && !fade.is_done(now));
        let opacity = self.fade.map_or(wanted, |fade| fade.at(now));
        self.shown = Some(opacity);
        opacity
    }
}

impl Island {
    pub fn set_see_through(
        &mut self,
        look: SeeThrough,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dim.look = look;
        self.read_wallpaper(cx);
        self.changed(window, cx);
    }

    pub fn set_side_themes(&mut self, closed: Option<Rc<Theme>>, peek: Option<Rc<Theme>>, cx: &mut Context<Self>) {
        let same = |one: &Option<Rc<Theme>>, other: &Option<Rc<Theme>>| {
            one.as_ref().map(|theme| &theme.colors) == other.as_ref().map(|theme| &theme.colors)
        };
        if same(&self.dim.closed_theme, &closed) && same(&self.dim.peek_theme, &peek) {
            return;
        }
        (self.dim.closed_theme, self.dim.peek_theme) = (closed, peek);
        cx.notify();
    }

    fn side_looks(&self, main: &Rc<Theme>) -> (Look, Look) {
        let (closed, open) = self.own_themes(main);
        (closed.look, open.look)
    }

    pub(super) fn side_themes(&self, main: &Rc<Theme>) -> (Rc<Theme>, Rc<Theme>) {
        let (closed, open) = self.own_themes(main);
        let look = &self.dim.look;
        let open_material = look.peek.filter(|_| self.dim.glaze.peeked()).map_or(look.material, |worn| worn.material);
        let closed_material = look.closed.map_or(look.material, |worn| worn.material);
        (self.dim.on_glass(0, closed_material, closed), self.dim.on_glass(1, open_material, open))
    }

    fn own_themes(&self, main: &Rc<Theme>) -> (Rc<Theme>, Rc<Theme>) {
        let peeking = self.dim.glaze.peeked();
        let open = self.dim.peek_theme.clone().filter(|_| peeking).unwrap_or_else(|| Rc::clone(main));
        let closed = if peeking { Rc::clone(&open) } else { self.dim.closed_theme.clone().unwrap_or_else(|| Rc::clone(main)) };
        (closed, open)
    }

    #[cfg(test)]
    pub fn opacity(&self) -> f64 {
        self.dim.shown.unwrap_or(1.0)
    }

    fn may_dim(&self, at: f64) -> bool {
        let somebody_waits = self.lines.needs_you()
            || self
                .trail
                .iter()
                .any(|entry| self.desk.lane(&entry.plugin, entry.lane) == Lane::NeedsYou);
        #[cfg(target_os = "macos")]
        let numbered = self.has_mac_space_row();
        #[cfg(not(target_os = "macos"))]
        let numbered = false;
        let busy = numbered
            || self.away.pressing
            || self.away.carrying
            || self.away.is_away()
            || self.keyboard.holds()
            || self.said.is_some()
            || self.lists_more();
        self.face == Face::Bar
            && !self.is_open()
            && !busy
            && !somebody_waits
            && self.desk.banners().shown().is_none()
            && !self.desk.stays_out(at)
    }

    pub(super) fn watch_quiet(&mut self, at: f64) {
        let after = self.dim.look.idle.map(|idle| idle.after_ms);
        self.dim.quiet.watch(after.filter(|_| self.may_dim(at)), at);
    }

    pub(super) fn see_through(&mut self, window: &mut Window, cx: &mut Context<Self>) -> (f32, f32) {
        let at = now(cx);
        self.watch_quiet(at);
        let due = self.dim.due_at(at);
        if due.is_some() && due != std::mem::replace(&mut self.dim.asked, due) {
            cx.defer_in(window, |island, window, cx| island.schedule(window, cx));
        }
        let still = self.settings.motion.reduced || cx.reduce_motion();
        let motion = Self::theme(cx).motion;
        let opacity = self.dim.step(still, &motion, at);
        (self.dim.look.ground as f32, opacity as f32)
    }

    pub(super) fn wake_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dim.quiet.touched(now(cx)) {
            self.changed(window, cx);
        }
    }
}

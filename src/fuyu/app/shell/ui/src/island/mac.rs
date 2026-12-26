use std::{
    f64::consts::{FRAC_PI_2, PI},
    rc::Rc,
    time::{Duration, Instant},
};

use app_kit::{
    Lang, Look, Size, Theme, Tone,
    icon::{Icon, IconSource},
    unit,
};
use app_shell_core::{
    motion::curve::{EASE, EASE_IN_OUT, EASE_OUT},
    open::haptic::{Haptic, Strength},
    place::Notch,
};
use app_shell_native::{
    Pixels as NativePixels,
    space::{SpaceDirection, SpaceSwitch},
};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, Hsla, InteractiveElement, IntoElement,
    ParentElement, PathBuilder, Pixels, Role, SharedString, StatefulInteractiveElement, Styled,
    Task, Window, canvas, point, px, size,
};

use super::{Face, Island};
use crate::letters::lettered;

const RING_GAP: f64 = 2.0;
const NOTCH_BOTTOM_RADIUS: f64 = 8.0;
const NOTCH_EAR_RADIUS: f64 = 4.0;
const COMET_SPAN: f64 = 0.18;
const FALL_SPAN: f64 = 0.22;
const RING_STEPS: usize = 36;
const STREAK_STEPS: usize = 24;

#[derive(Clone, Copy, Debug)]
struct ActiveSweep {
    direction: Option<SpaceDirection>,
    since: Instant,
    duration: Duration,
}

#[derive(Clone, Copy, Debug)]
struct ActiveSpaceNotice {
    desktop: u32,
    since: Instant,
    duration: Duration,
    enter: Duration,
    leave: Duration,
}

pub(super) struct Mac {
    born: Option<Instant>,
    chosen_haptic: Option<Strength>,
    haptic: Haptic,
    tap: Rc<dyn Fn(Strength)>,
    space_sweep: bool,
    space_number: bool,
    sweep: Option<ActiveSweep>,
    notice: Option<ActiveSpaceNotice>,
    notice_opacity: f64,
    sweep_wake: Option<Task<()>>,
    notice_wake: Option<Task<()>>,
}

impl Default for Mac {
    fn default() -> Self {
        Self {
            born: None,
            chosen_haptic: None,
            haptic: Haptic::default(),
            tap: Rc::new(|_| {}),
            space_sweep: true,
            space_number: true,
            sweep: None,
            notice: None,
            notice_opacity: 1.0,
            sweep_wake: None,
            notice_wake: None,
        }
    }
}

fn native_tap(strength: Strength) {
    use app_shell_native::haptic::{HapticStrength, perform};
    let mapped = match strength {
        Strength::Light => HapticStrength::Light,
        Strength::Medium => HapticStrength::Medium,
        Strength::Strong => HapticStrength::Strong,
    };
    perform(mapped);
}

fn space_words(desktop: u32, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("桌面 {desktop}").into(),
        Lang::En => format!("Desktop {desktop}").into(),
    }
}

fn space_row(text: SharedString, opacity: f64, theme: &Theme) -> AnyElement {
    lettered(theme)
        .id("space-notice")
        .role(Role::Status)
        .aria_label(text.clone())
        .min_w_0()
        .max_w_full()
        .overflow_hidden()
        .flex()
        .items_center()
        .gap(unit(6.0))
        .whitespace_nowrap()
        .text_size(theme.text_size(Size::S))
        .line_height(theme.line_height(Size::S))
        .text_color(theme.colors.text)
        .opacity(opacity as f32)
        .child(Icon::new(IconSource::Name("monitor".into())).size(Size::S).paint(Tone::Dim))
        .child(text)
        .into_any_element()
}

#[derive(Clone, Copy)]
struct RingGeometry {
    island_width: f64,
    l: f64,
    rx: f64,
    e: f64,
    rr: f64,
    corner_y: f64,
    bottom: f64,
    len_ear: f64,
    len_side: f64,
    len_corner: f64,
    len_bottom: f64,
    total: f64,
}

impl RingGeometry {
    fn of(notch: Notch, (island_width, island_height): (f64, f64)) -> Option<Self> {
        if ![notch.width, notch.height, island_width, island_height]
            .into_iter()
            .all(f64::is_finite)
            || notch.width <= 0.0
            || notch.height <= 0.0
            || island_width <= 0.0
            || island_height <= 0.0
        {
            return None;
        }
        let (n, h) = (notch.width, notch.height);
        let mid = island_width / 2.0;
        let x = mid - n / 2.0;
        let r = NOTCH_BOTTOM_RADIUS.min(n / 2.0).min(h / 2.0);
        let e = NOTCH_EAR_RADIUS.min(h / 2.0);
        let bottom = h + RING_GAP;
        let (l, rx) = (x - RING_GAP, x + n + RING_GAP);
        let rr = r + RING_GAP;
        let corner_y = h - r;
        let len_ear = FRAC_PI_2 * e;
        let len_side = (corner_y - e).max(0.0);
        let len_corner = FRAC_PI_2 * rr;
        let len_bottom = ((rx - rr) - (l + rr)).max(0.0);
        let total = 2.0 * (len_ear + len_side + len_corner) + len_bottom;
        (total > 0.0).then_some(Self {
            island_width,
            l,
            rx,
            e,
            rr,
            corner_y,
            bottom,
            len_ear,
            len_side,
            len_corner,
            len_bottom,
            total,
        })
    }

    fn point_at(&self, fraction: f64) -> (f64, f64) {
        let mut along = fraction.clamp(0.0, 1.0) * self.total;
        if along <= self.len_ear {
            let u = if self.len_ear > 0.0 { along / self.len_ear } else { 0.0 };
            let angle = -FRAC_PI_2 + u * FRAC_PI_2;
            return (self.l - self.e + self.e * angle.cos(), self.e + self.e * angle.sin());
        }
        along -= self.len_ear;
        if along <= self.len_side {
            return (self.l, self.e + along);
        }
        along -= self.len_side;
        if along <= self.len_corner {
            let u = if self.len_corner > 0.0 { along / self.len_corner } else { 0.0 };
            let angle = PI - u * FRAC_PI_2;
            return (
                self.l + self.rr + self.rr * angle.cos(),
                self.corner_y + self.rr * angle.sin(),
            );
        }
        along -= self.len_corner;
        if along <= self.len_bottom {
            return (self.l + self.rr + along, self.bottom);
        }
        along -= self.len_bottom;
        if along <= self.len_corner {
            let u = if self.len_corner > 0.0 { along / self.len_corner } else { 0.0 };
            let angle = FRAC_PI_2 - u * FRAC_PI_2;
            return (
                self.rx - self.rr + self.rr * angle.cos(),
                self.corner_y + self.rr * angle.sin(),
            );
        }
        along -= self.len_corner;
        if along <= self.len_side {
            return (self.rx, self.corner_y - along);
        }
        along -= self.len_side;
        let u = if self.len_ear > 0.0 { (along / self.len_ear).min(1.0) } else { 1.0 };
        let angle = PI + u * FRAC_PI_2;
        (self.rx + self.e + self.e * angle.cos(), self.e + self.e * angle.sin())
    }

    fn sample(&self, from: f64, to: f64, steps: usize, mirror: bool) -> Vec<(f64, f64)> {
        if to <= from || steps == 0 {
            return Vec::new();
        }
        (0..=steps)
            .map(|step| {
                let u = from + (to - from) * (step as f64 / steps as f64);
                let (x, y) = self.point_at(u);
                (if mirror { self.island_width - x } else { x }, y)
            })
            .collect()
    }
}

pub(crate) fn sweep_runs(
    direction: Option<SpaceDirection>,
    notch: Notch,
    island: (f64, f64),
    share: f64,
) -> Vec<Vec<(f64, f64)>> {
    let Some(ring) = RingGeometry::of(notch, island) else {
        return Vec::new();
    };
    let eased = EASE_IN_OUT.at(share.clamp(0.0, 1.0));
    match direction {
        Some(dir) => {
            let head = eased * (1.0 + COMET_SPAN);
            let from = (head - COMET_SPAN).clamp(0.0, 1.0);
            let to = head.clamp(0.0, 1.0);
            let run = ring.sample(from, to, STREAK_STEPS, dir == SpaceDirection::Left);
            run.is_empty().then(Vec::new).unwrap_or_else(|| vec![run])
        }
        None => {
            let span = 0.5 * FALL_SPAN;
            let head = eased * (0.5 + span);
            let from = (head - span).clamp(0.0, 0.5);
            let to = head.clamp(0.0, 0.5);
            let left = ring.sample(from, to, STREAK_STEPS, false);
            let right = ring.sample(from, to, STREAK_STEPS, true);
            if left.is_empty() {
                Vec::new()
            } else {
                vec![left, right]
            }
        }
    }
}

pub(crate) fn sweep_colors(theme: &Theme) -> (Hsla, Hsla) {
    let ink = match theme.look {
        Look::Dark => theme.colors.knob,
        Look::Light => theme.colors.accent,
    };
    (ink, ink)
}

fn streak_alpha(share: f64) -> f32 {
    if share <= 0.0 || share >= 1.0 {
        0.0
    } else if share < 0.12 {
        (share / 0.12) as f32
    } else if share > 0.80 {
        ((1.0 - share) / 0.20) as f32
    } else {
        1.0
    }
}

fn flash_alpha(share: f64) -> f32 {
    let eased = EASE_OUT.at(share.clamp(0.0, 1.0));
    let raw = if eased <= 0.0 || eased >= 1.0 {
        0.0
    } else if eased < 0.25 {
        eased / 0.25
    } else if eased > 0.60 {
        (1.0 - eased) / 0.40
    } else {
        1.0
    };
    (raw * 0.46) as f32
}

fn paint_polyline(points: &[(f64, f64)], width: f32, color: Hsla, bounds: Bounds<Pixels>, window: &mut Window) {
    if points.len() < 2 || color.a <= 0.0 {
        return;
    }
    let mut path = PathBuilder::stroke(px(width));
    for (index, &(x, y)) in points.iter().enumerate() {
        let spot = bounds.origin + point(px(x as f32), px(y as f32));
        if index == 0 {
            path.move_to(spot);
        } else {
            path.line_to(spot);
        }
    }
    if let Ok(built) = path.build() {
        window.paint_path(built, color);
    }
}

impl Island {
    pub fn set_hover_haptic(&mut self, chosen: Option<Strength>) {
        self.mac.chosen_haptic = chosen;
    }

    pub fn set_space_switch(&mut self, sweep: bool, number: bool, cx: &mut Context<Self>) {
        self.mac.space_sweep = sweep;
        self.mac.space_number = number;
        if !sweep {
            self.mac.sweep = None;
            self.mac.sweep_wake = None;
        }
        if !number {
            self.mac.notice = None;
            self.mac.notice_wake = None;
        }
        cx.notify();
    }

    pub fn panel_area(&self) -> Option<NativePixels> {
        if let Some(seat) = self.seat() {
            return Some(seat.panel.frame());
        }
        let window = self.put.window();
        window
            .is_usable()
            .then(|| NativePixels::new(window.left, window.top, window.width, window.height))
    }

    fn real_notch_bar(&self) -> Option<Notch> {
        let notch = self
            .lines
            .notch()
            .filter(|notch| !notch.simulated && notch.width > 0.0 && notch.height > 0.0)?;
        let bar = self.wanted_face() == Face::Bar
            && !self.is_open()
            && !self.away.is_away()
            && !self.put.is_dragging()
            && !self.is_hidden()
            && !self.desk.is_quiet()
            && !self.away.yielding.quiet;
        bar.then_some(notch)
    }

    fn clear_mac_space(&mut self) {
        self.mac.sweep = None;
        self.mac.notice = None;
        self.mac.sweep_wake = None;
        self.mac.notice_wake = None;
        self.mac.notice_opacity = 1.0;
    }

    fn schedule_mac_sweep(&mut self, wait: Duration, cx: &mut Context<Self>) {
        self.mac.sweep_wake = Some(cx.spawn(async move |island, cx| {
            cx.background_executor().timer(wait).await;
            drop(island.update(cx, |island, cx| {
                island.step_mac(cx);
                if let Some(sweep) = island.mac.sweep {
                    let elapsed = cx
                        .background_executor()
                        .now()
                        .saturating_duration_since(sweep.since);
                    if let Some(left) = sweep.duration.checked_sub(elapsed)
                        && !left.is_zero()
                    {
                        island.schedule_mac_sweep(left, cx);
                    }
                }
                cx.notify();
            }));
        }));
    }

    fn schedule_mac_notice(&mut self, wait: Duration, cx: &mut Context<Self>) {
        self.mac.notice_wake = Some(cx.spawn(async move |island, cx| {
            cx.background_executor().timer(wait).await;
            drop(island.update(cx, |island, cx| {
                island.step_mac(cx);
                if let Some(notice) = island.mac.notice {
                    let elapsed = cx
                        .background_executor()
                        .now()
                        .saturating_duration_since(notice.since);
                    if let Some(left) = notice.duration.checked_sub(elapsed)
                        && !left.is_zero()
                    {
                        island.schedule_mac_notice(left, cx);
                    }
                }
                cx.notify();
            }));
        }));
    }

    pub fn space_switched(&mut self, switched: SpaceSwitch, cx: &mut Context<Self>) {
        if self.real_notch_bar().is_none() || (!self.mac.space_sweep && !self.mac.space_number) {
            return;
        }
        let at = cx.background_executor().now();
        let motion = Self::theme(cx).motion;
        let reduced = self.settings.motion.reduced || cx.reduce_motion();
        let mut changed = false;

        if self.mac.space_sweep && !reduced {
            let wait = motion.slow + motion.slow;
            self.mac.sweep = Some(ActiveSweep {
                direction: switched.direction,
                since: at,
                duration: wait,
            });
            self.schedule_mac_sweep(wait, cx);
            changed = true;
        } else {
            changed |= self.mac.sweep.take().is_some();
            self.mac.sweep_wake = None;
        }

        if self.mac.space_number
            && let Some(desktop) = switched.desktop.filter(|_| switched.desktops > 1)
        {
            let wait = motion.blink;
            let shows_already = self.mac.notice.is_some();
            self.mac.notice = Some(ActiveSpaceNotice {
                desktop,
                since: at,
                duration: wait,
                enter: if shows_already {
                    Duration::ZERO
                } else {
                    motion.base
                },
                leave: motion.fast,
            });
            self.mac.notice_opacity = if reduced || shows_already {
                1.0
            } else {
                0.0
            };
            let wake = if !reduced && wait > motion.fast {
                wait - motion.fast
            } else {
                wait
            };
            self.schedule_mac_notice(wake, cx);
            changed = true;
        } else {
            changed |= self.mac.notice.take().is_some();
            self.mac.notice_wake = None;
            self.mac.notice_opacity = 1.0;
        }

        if changed {
            cx.notify();
        }
    }

    pub(super) fn step_mac(&mut self, cx: &App) {
        if self.real_notch_bar().is_none() {
            self.clear_mac_space();
            return;
        }
        let at = cx.background_executor().now();
        let reduced = self.settings.motion.reduced || cx.reduce_motion();
        if reduced
            || !self.mac.space_sweep
            || self
                .mac
                .sweep
                .is_some_and(|sweep| at.saturating_duration_since(sweep.since) >= sweep.duration)
        {
            self.mac.sweep = None;
            self.mac.sweep_wake = None;
        }

        if !self.mac.space_number
            || self
                .mac
                .notice
                .is_some_and(|notice| at.saturating_duration_since(notice.since) >= notice.duration)
        {
            self.mac.notice = None;
            self.mac.notice_wake = None;
            self.mac.notice_opacity = 1.0;
            return;
        }
        if let Some(notice) = self.mac.notice {
            if reduced {
                self.mac.notice_opacity = 1.0;
            } else {
                let elapsed = at.saturating_duration_since(notice.since);
                let left = notice.duration.saturating_sub(elapsed);
                self.mac.notice_opacity = if !notice.enter.is_zero() && elapsed < notice.enter {
                    EASE.at(elapsed.as_secs_f64() / notice.enter.as_secs_f64())
                } else if !notice.leave.is_zero() && left < notice.leave {
                    EASE.at(left.as_secs_f64() / notice.leave.as_secs_f64())
                } else {
                    1.0
                };
            }
        }
    }

    pub(crate) fn mac_is_moving(&self, cx: &App) -> bool {
        let reduced = self.settings.motion.reduced || cx.reduce_motion();
        let at = cx.background_executor().now();
        if !reduced
            && self
                .mac
                .sweep
                .is_some_and(|sweep| at.saturating_duration_since(sweep.since) < sweep.duration)
        {
            return true;
        }
        !reduced
            && self.mac.notice.is_some_and(|notice| {
                let elapsed = at.saturating_duration_since(notice.since);
                let left = notice.duration.saturating_sub(elapsed);
                elapsed < notice.enter || left <= notice.leave
            })
    }

    pub(super) fn has_mac_space_row(&self) -> bool {
        self.mac.notice.is_some() && self.real_notch_bar().is_some()
    }

    pub(super) fn mac_space_measured(
        &self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<(SharedString, f64)> {
        let notice = self.mac.notice.filter(|_| self.real_notch_bar().is_some())?;
        let text = space_words(notice.desktop, theme.lang);
        let room = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let drawn = space_row(text.clone(), 1.0, theme).layout_as_root(room, window, cx);
        Some((text, f64::from(f32::from(drawn.width)).ceil()))
    }

    pub(super) fn draw_mac_space_row(&self, theme: &Theme) -> Option<AnyElement> {
        let notice = self.mac.notice.filter(|_| self.real_notch_bar().is_some())?;
        let text = space_words(notice.desktop, theme.lang);
        Some(space_row(text, self.mac.notice_opacity, theme))
    }

    pub(super) fn draw_mac_sweep(
        &self,
        theme: &Theme,
        (width, height): (f32, f32),
        cx: &App,
    ) -> Option<AnyElement> {
        if self.settings.motion.reduced || cx.reduce_motion() {
            return None;
        }
        let notch = self.real_notch_bar()?;
        let sweep = self.mac.sweep?;
        if sweep.duration.is_zero() {
            return None;
        }
        let elapsed = cx
            .background_executor()
            .now()
            .saturating_duration_since(sweep.since);
        if elapsed >= sweep.duration {
            return None;
        }
        let share = (elapsed.as_secs_f64() / sweep.duration.as_secs_f64()).clamp(0.0, 1.0);
        let stage = (f64::from(width), f64::from(height));
        let ring = RingGeometry::of(notch, stage)?;
        let full = ring.sample(0.0, 1.0, RING_STEPS, false);
        let runs = sweep_runs(sweep.direction, notch, stage, share);
        let flash = flash_alpha(share);
        let alpha = streak_alpha(share);
        let (glow, core) = sweep_colors(theme);
        Some(
            canvas(
                |_, _, _| (),
                move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
                    paint_polyline(&full, 1.0, glow.opacity(flash), bounds, window);
                    for run in &runs {
                        paint_polyline(run, 5.0, glow.opacity(alpha * 0.28), bounds, window);
                        paint_polyline(run, 2.6, glow.opacity(alpha * 0.62), bounds, window);
                        paint_polyline(run, 1.5, core.opacity(alpha), bounds, window);
                    }
                },
            )
            .absolute()
            .size_full()
            .into_any_element(),
        )
    }

    pub(crate) fn arm_mac_haptic(&mut self) {
        self.mac.tap = Rc::new(native_tap);
    }

    pub(crate) fn forget_mac_hover(&mut self) {
        self.mac.haptic.forget_inside();
        self.clear_mac_space();
    }

    pub(super) fn look_haptic(&mut self, inside: bool, cx: &App) {
        let now = cx.background_executor().now();
        let born = *self.mac.born.get_or_insert(now);
        let at = now.saturating_duration_since(born).as_secs_f64() * 1000.0;
        let is_quiet_bar = self.face == Face::Bar
            && self.wanted_face() == Face::Bar
            && !self.is_open()
            && !self.is_tucked()
            && !self.put.is_dragging()
            && !self.is_hidden();
        if let Some(strength) =
            self.mac
                .haptic
                .looked(self.mac.chosen_haptic, is_quiet_bar, inside, at)
        {
            (self.mac.tap)(strength);
        }
    }

    #[cfg(test)]
    pub(crate) fn on_hover_haptic(&mut self, tap: Rc<dyn Fn(Strength)>) {
        self.mac.tap = tap;
    }

    #[cfg(test)]
    pub(crate) fn has_mac_sweep(&self) -> bool {
        self.mac.sweep.is_some() && self.real_notch_bar().is_some()
    }

    #[cfg(test)]
    pub(crate) fn mac_notice_opacity(&self) -> f64 {
        self.mac.notice_opacity
    }
}

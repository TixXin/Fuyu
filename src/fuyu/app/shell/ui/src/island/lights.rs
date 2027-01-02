use app_kit::{Reached, Size, Theme, Tone, lively, over, unit};
use app_shell_core::arbiter::{
    attention::{FLASH_MAX_MS, Interrupt},
    banner::{Banner, Closed},
    desk::Desk,
    limits::{Tone as Signal, cut},
    notices::Notices,
    signals::Signals,
};
use app_shell_native::Outline;
use gpui::{
    AnyElement, Context, Hsla, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::{Island, now};
use crate::{host::Notice, letters::lettered};

struct Lit {
    plugin: String,
    id: String,
    tone: Tone,
    since: f64,
}

impl Lit {
    fn matches(&self, banner: &Banner) -> bool {
        banner.is(&self.plugin, &self.id)
    }
}

#[derive(Default)]
pub(super) struct Lights {
    pub signals: Signals,
    flash: Option<Lit>,
    pulse: Option<Lit>,
}

fn kit(signal: Signal) -> Tone {
    match signal {
        Signal::Accent => Tone::Accent,
        Signal::Success => Tone::Good,
        Signal::Warning => Tone::Warn,
        Signal::Danger => Tone::Danger,
        Signal::Info => Tone::Info,
    }
}

fn signal(tone: Tone) -> Signal {
    match tone {
        Tone::Plain | Tone::Dim | Tone::Accent => Signal::Accent,
        Tone::Good => Signal::Success,
        Tone::Warn => Signal::Warning,
        Tone::Danger => Signal::Danger,
        Tone::Info => Signal::Info,
    }
}

impl Lights {
    pub(super) fn offer(&mut self, notice: &Notice, settings: &Notices, at: f64) {
        self.signals.offer(&notice.banner, signal(notice.tone), settings, at);
    }

    pub(super) fn due_at(&self) -> Option<f64> {
        let end = self.flash.as_ref().map(|lit| lit.since + FLASH_MAX_MS);
        [end, self.signals.due_at()].into_iter().flatten().min_by(f64::total_cmp)
    }

    pub(super) fn close(&mut self, banner: &Banner, why: Closed) {
        self.signals.close(banner, why);
        self.flash.take_if(|lit| lit.matches(banner));
        self.pulse.take_if(|lit| lit.matches(banner));
    }

    pub(super) fn tick(&mut self, desk: &Desk, settings: &Notices, at: f64) {
        self.signals.tick(desk, settings, at);
        let gone = |lit: &Lit| {
            desk.is_quiet() || desk.banners().shown().is_none_or(|banner| !lit.matches(banner))
        };
        self.flash.take_if(|lit| gone(lit) || !settings.route(&lit.plugin, &lit.id).flash);
        self.pulse.take_if(|lit| gone(lit) || !settings.pulse || !desk.may_light(&lit.plugin));
    }
}

impl Island {
    pub(super) fn start_lights(&mut self, banner: &Banner, at: f64, cx: &Context<Self>) {
        let Some(notice) = self.notices.iter().find(|item| item.banner.is(&banner.plugin, &banner.id)) else {
            return;
        };
        let settings = &self.reminders.settings;
        let tone = kit(signal(notice.tone));
        let lit = || Lit { plugin: banner.plugin.clone(), id: banner.id.clone(), tone, since: at };
        if self.desk.may_light(&banner.plugin) {
            self.lights.offer(notice, settings, at);
            if settings.pulse && !self.stands_still(cx) {
                self.lights.pulse = Some(lit());
            }
        }
        if settings.route(&banner.plugin, &banner.id).flash
            && !self.is_open() && !self.is_tucked()
            && !banner.stays() && !banner.has_view && banner.buttons.is_empty()
            && !banner.cause.must_reach_user() && !banner.title.is_empty()
            && self.desk.accompany(Interrupt::Flash, at)
        {
            self.lights.flash = Some(lit());
        }
    }

    pub(super) fn flashing(&self) -> bool {
        !self.is_open() && !self.is_tucked() && self.lights.flash.as_ref().is_some_and(|lit| {
            self.desk.banners().shown().is_some_and(|banner| {
                lit.matches(banner) && !banner.stays() && !banner.has_view && banner.buttons.is_empty()
            })
        })
    }

    pub(super) fn finish_flash(&mut self, at: f64, cx: &mut Context<Self>) {
        if self.lights.flash.as_ref().is_some_and(|lit| at >= lit.since + FLASH_MAX_MS) {
            let remove = self.flashing();
            self.lights.flash = None;
            if remove {
                let told = self.desk.looked_away(at);
                self.hear(told, cx);
            }
        }
    }

    pub(super) fn draw_flash(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let lit = self.lights.flash.as_ref().filter(|_| self.flashing())?;
        let banner = self.desk.banners().shown()?;
        let (plugin, id) = (lit.plugin.clone(), lit.id.clone());
        let can_open = self.notices.iter().any(|one| lit.matches(&one.banner) && self.can_open_notice(one));
        let gap = self.lines.notch().map_or(0.0, |notch| notch.width);
        let side = |text: &str| div().flex_1().min_w_0().truncate().child(cut(text, 24));
        self.aiming.buttons.borrow_mut().clear();
        self.peek.item_spots.borrow_mut().clear();
        Some(lettered(theme)
            .id("notice-flash")
            .role(if can_open { Role::Button } else { Role::Status })
            .aria_label(format!("{} {}", banner.title, banner.body).trim().to_owned())
            .flex()
            .w(px(self.plan.width as f32))
            .h(px(self.bar_height() as f32))
            .px(unit(12.0))
            .items_center()
            .text_color(theme.tone(lit.tone))
            .text_size(theme.text_size(Size::S))
            .child(side(&banner.title))
            .child(div().flex_none().w(px(gap as f32 + 10.0)))
            .child(side(&banner.body).text_right())
            .when(can_open, |made| {
                let focus = theme.colors.focus;
                made.tab_index(0).tab_stop(lively(cx)).cursor_pointer()
                    .focus_visible(move |style| style.bg(focus.opacity(0.25)))
                    .on_activate(cx.listener(move |island, click, window, cx| {
                        cx.stop_propagation();
                        if !island.was_dragged(click) {
                            island.open_banner(&plugin, &id, window, cx);
                        }
                    }))
            })
            .into_any_element())
    }

    pub(super) fn draw_lights(
        &mut self,
        theme: &Theme,
        shape: Outline,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Hsla, Option<AnyElement>) {
        let still = self.stands_still(cx);
        if still {
            self.lights.pulse = None;
        }
        let base = theme.colors.base;
        if self.is_hidden() || self.desk.is_quiet() || self.is_tucked() {
            return (base, None);
        }
        let at = now(cx);
        let (glow, tint) = self.lights.signals.colors(&self.desk, at);
        let ground = tint.map_or(base, |tone| over(theme.wash(kit(tone)), base));
        if self.picture.is_some() {
            return (ground, None);
        }
        let pulse = self.lights.pulse.as_ref().and_then(|lit| {
            let phase = (at - lit.since) / (theme.motion.slow.as_secs_f64() * 1000.0).max(1.0);
            (0.0..2.0).contains(&phase).then_some((lit.tone, phase))
        });
        if !still && (pulse.is_some() || glow.is_some()) {
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
        let wave = |phase: f64| (phase * std::f64::consts::PI).sin().abs() as f32;
        let ring = pulse.map(|(tone, phase)| (tone, wave(phase))).or_else(|| {
            let period = (theme.motion.blink.as_secs_f64() * 1000.0).max(1.0);
            glow.map(|tone| (kit(tone), if still { 0.75 } else { 0.25 + 0.65 * wave(at / period) }))
        });
        let ring = ring.or_else(|| self.glowing_mark().map(|tone| (tone, 0.75)));
        let rim = ring.map(|(tone, opacity)| {
            div().absolute().top_0().left_0().size_full()
                .rounded_tl(px(shape.circled(shape.radii[0])))
                .rounded_tr(px(shape.circled(shape.radii[1])))
                .rounded_br(px(shape.circled(shape.radii[2])))
                .rounded_bl(px(shape.circled(shape.radii[3])))
                .border_2().border_color(theme.tone(tone).opacity(opacity))
                .into_any_element()
        });
        (ground, rim)
    }
}

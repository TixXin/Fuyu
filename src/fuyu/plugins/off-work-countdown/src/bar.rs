use fuyu_plugin::Cx;
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Banner, Clock, IconSource, Level, Tone, Trail, button};
use fuyu_system_base::timer::{At, Cancel, Every, TimerV1};

use crate::model::{BarStyle, OffWorkSettings};
use crate::page::{bar_prefix, phase_title};
use crate::schedule::{OffWorkEvaluation, OffWorkPhase, bubble_window, evaluate_off_work, format_bar_clock, next_clock_out_utc_ms, next_transition_utc_ms};
use crate::{Act, BANNER, BAR, OffWork};

pub const PHASE_TIMER: &str = "phase";
pub const OFF_WORK_TIMER: &str = "off-work";
pub const TICK_TIMER: &str = "tick";

impl OffWork {
    pub(crate) fn refresh(&mut self, cx: &mut Cx<Act>) {
        let settings = OffWorkSettings::read(cx);
        let now_ms = cx.now_ms() as i64;
        let offset = self.offset_minutes(cx);
        let eval = evaluate_off_work(now_ms, offset, &settings, &self.holidays);
        match eval {
            Ok(eval) => {
                self.place_bar(&eval, &settings, cx);
                self.place_banner(&eval, &settings, now_ms, cx);
                self.arm_timers(&eval, &settings, now_ms, offset, cx);
            }
            Err(_) => {
                self.clear_bar(cx);
                self.clear_banner(cx);
                self.cancel_timer(PHASE_TIMER, cx);
                self.cancel_timer(OFF_WORK_TIMER, cx);
                self.set_tick(None, cx);
            }
        }
    }

    fn place_bar(&mut self, eval: &OffWorkEvaluation, settings: &OffWorkSettings, cx: &mut Cx<Act>) {
        if !settings.show_in_bar {
            self.clear_bar(cx);
            return;
        }
        let Some(target_utc_ms) = eval.target_utc_ms else {
            self.clear_bar(cx);
            return;
        };
        let zh = cx.locale().starts_with("zh");
        let title = phase_title(eval, cx);
        let clock_text = format_bar_clock(eval.remaining_ms, settings.show_seconds, zh);
        let name = format!("{title} · {clock_text}");
        let target = u64::try_from(target_utc_ms.max(0)).unwrap_or(0);
        let mut trail = Trail {
            name,
            level: Level::Ambient,
            tone: match eval.phase {
                OffWorkPhase::ToLunch | OffWorkPhase::ToOffWork => Tone::Plain,
                OffWorkPhase::AfterWork => Tone::Dim,
                OffWorkPhase::RestDay => Tone::Good,
            },
            time: Some(Clock::Countdown(target)),
            ..Trail::default()
        };
        match settings.bar_style {
            BarStyle::Compact => {}
            BarStyle::Icon => {
                trail.icon = Some(IconSource::Name("sunset".to_owned()));
            }
            BarStyle::Label => {
                trail.text = bar_prefix(eval, cx).to_owned();
            }
        }
        self.bar_shown = true;
        cx.trail(BAR, &trail);
    }

    fn clear_bar(&mut self, cx: &mut Cx<Act>) {
        if std::mem::take(&mut self.bar_shown) {
            cx.hide_trail(BAR);
        }
    }

    fn place_banner(&mut self, eval: &OffWorkEvaluation, settings: &OffWorkSettings, now_ms: i64, cx: &mut Cx<Act>) {
        let Some((shift_key, ttl_ms)) = bubble_window(eval, settings, now_ms) else {
            self.clear_banner(cx);
            return;
        };
        if self.bubble_dismissed_shift.as_deref() == Some(shift_key.as_str()) {
            self.clear_banner(cx);
            return;
        }
        let banner = Banner {
            title: cx.t("banner.title").to_owned(),
            body: cx.t("banner.body").to_owned(),
            icon: Some(IconSource::Name("sunset".to_owned())),
            tone: Tone::Good,
            level: Level::Active,
            buttons: vec![button(cx.t("banner.dismiss")).on(Act::DismissBanner(shift_key.clone()))],
            ttl_ms,
            ..Banner::default()
        };
        self.banner_shift = Some(shift_key);
        cx.banner(BANNER, &banner);
    }

    pub(crate) fn clear_banner(&mut self, cx: &mut Cx<Act>) {
        if self.banner_shift.take().is_some() {
            cx.hide_banner(BANNER);
        }
    }

    fn arm_timers(
        &mut self,
        eval: &OffWorkEvaluation,
        settings: &OffWorkSettings,
        now_ms: i64,
        offset: i32,
        cx: &mut Cx<Act>,
    ) {
        let phase_at = next_transition_utc_ms(eval, now_ms, offset);
        if self.phase_timer_at != Some(phase_at) {
            self.phase_timer_at = Some(phase_at);
            self.set_at(PHASE_TIMER, phase_at, cx);
        }
        let wanted_off_work = if settings.off_work_bubble {
            next_clock_out_utc_ms(now_ms, offset, settings, &self.holidays)
        } else {
            None
        };
        if self.off_work_timer_at != wanted_off_work {
            self.off_work_timer_at = wanted_off_work;
            match wanted_off_work {
                Some(at_ms) => self.set_at(OFF_WORK_TIMER, at_ms, cx),
                None => self.cancel_timer(OFF_WORK_TIMER, cx),
            }
        }
        let wanted_tick = self.desired_tick_ms(eval, settings);
        self.set_tick(wanted_tick, cx);
    }

    fn desired_tick_ms(&self, eval: &OffWorkEvaluation, settings: &OffWorkSettings) -> Option<u64> {
        if !self.page_visible {
            return None;
        }
        let active_shift = matches!(eval.phase, OffWorkPhase::ToLunch | OffWorkPhase::ToOffWork) && !eval.in_lunch;
        if settings.show_earnings && active_shift {
            return Some(1_000);
        }
        if settings.show_seconds && eval.remaining_ms >= 86_400_000 {
            return Some(1_000);
        }
        if !settings.show_seconds || active_shift {
            return Some(15_000);
        }
        None
    }

    pub(crate) fn set_tick(&mut self, wanted: Option<u64>, cx: &mut Cx<Act>) {
        if self.tick_ms == wanted {
            return;
        }
        self.tick_ms = wanted;
        let timer = cx.service::<TimerV1>();
        match wanted {
            Some(millis) => {
                cx.send(async move { timer.every(Caller::default(), Every { id: TICK_TIMER.to_owned(), millis }).await });
            }
            None => {
                cx.send(async move { timer.cancel(Caller::default(), Cancel { id: TICK_TIMER.to_owned() }).await.map(drop) });
            }
        }
    }

    fn set_at(&self, id: &str, at_ms: i64, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerV1>();
        let request = At { id: id.to_owned(), at_ms, notice: None };
        cx.send(async move { timer.at(Caller::default(), request).await });
    }

    pub(crate) fn cancel_timer(&mut self, id: &str, cx: &mut Cx<Act>) {
        if id == PHASE_TIMER {
            self.phase_timer_at = None;
        } else if id == OFF_WORK_TIMER {
            self.off_work_timer_at = None;
        }
        let timer = cx.service::<TimerV1>();
        let id = id.to_owned();
        cx.send(async move { timer.cancel(Caller::default(), Cancel { id }).await.map(drop) });
    }
}

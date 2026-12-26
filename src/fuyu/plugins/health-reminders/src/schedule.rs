use fuyu_plugin::Cx;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_base::timer::{Acted, After, At, Cancel, Due, Notice, Now, TimerV1};
use fuyu_system_data::fs::{FsV1, Put};
use fuyu_system_sound::audio::{AudioV1, Play};

use crate::chime::{CHIME_FILE, gentle_chime_wav};
use crate::model::{
    BREAK_SNOOZE_MINUTES, CoreKind, TIMER_EYE, TIMER_EYE_REST, TIMER_MIDNIGHT, TIMER_SEDENTARY,
    TIMER_WATER, Target, is_water_active, next_midnight_ms, should_reset_on_away,
};
use crate::settings::Config;
use crate::{Act, HealthReminders};

const ACTION_DONE: &str = "done";
const ACTION_START_REST: &str = "start-rest";
const ACTION_SNOOZE: &str = "snooze";
const SOUND_ID: &str = "health-chime";

#[derive(Clone, Copy)]
pub(crate) enum ArmMode {
    Replace,
    IfMissing,
}

pub(crate) fn arm_timer(
    id: &str,
    millis: u64,
    notice: Option<Notice>,
    mode: ArmMode,
    cx: &mut Cx<Act>,
) {
    let request = After {
        id: id.to_owned(),
        millis: millis.max(1),
        notice,
    };
    let timer = cx.service::<TimerV1>();
    cx.run(
        async move {
            match mode {
                ArmMode::Replace => timer.after(Caller::default(), request).await,
                ArmMode::IfMissing => timer.ensure(Caller::default(), request).await.map(drop),
            }
        },
        Act::TimerSet,
    );
}

pub(crate) fn cancel_timer(id: &str, cx: &mut Cx<Act>) {
    let request = Cancel { id: id.to_owned() };
    let timer = cx.service::<TimerV1>();
    cx.send(async move { timer.cancel(Caller::default(), request).await.map(drop) });
}

impl HealthReminders {
    pub(crate) fn arm_midnight(&self, now: u64, offset: i32, cx: &mut Cx<Act>) {
        let at_ms = next_midnight_ms(now, offset) as i64;
        let timer = cx.service::<TimerV1>();
        let request = At { id: TIMER_MIDNIGHT.into(), at_ms, notice: None };
        cx.run(async move { timer.at(Caller::default(), request).await }, Act::TimerSet);
    }

    pub(crate) fn arm_all(&self, now: u64, cfg: &Config, mode: ArmMode, cx: &mut Cx<Act>) {
        if self.is_paused() {
            self.cancel_active_timers(cx);
            return;
        }
        if cfg.sedentary_enabled && !self.sedentary.is_due() {
            let notice = self.notice_for(&Target::Core(CoreKind::Sedentary), cfg, cx);
            let left = self.sedentary.remaining(now, cfg.sedentary_interval_ms()).max(1);
            arm_timer(TIMER_SEDENTARY, left, Some(notice), mode, cx);
        } else {
            cancel_timer(TIMER_SEDENTARY, cx);
        }
        if is_water_active(self.cups_today, cfg) && !self.water.is_due() {
            let notice = self.notice_for(&Target::Core(CoreKind::Water), cfg, cx);
            let left = self.water.remaining(now, cfg.water_interval_ms()).max(1);
            arm_timer(TIMER_WATER, left, Some(notice), mode, cx);
        } else {
            cancel_timer(TIMER_WATER, cx);
        }
        if cfg.eye_enabled {
            if let Some(until) = self.eye_resting_until.filter(|u| *u > now) {
                cancel_timer(TIMER_EYE, cx);
                arm_timer(TIMER_EYE_REST, until.saturating_sub(now).max(1), None, mode, cx);
            } else if !self.eye.is_due() {
                cancel_timer(TIMER_EYE_REST, cx);
                let notice = self.notice_for(&Target::Core(CoreKind::Eye), cfg, cx);
                let left = self.eye.remaining(now, cfg.eye_interval_ms()).max(1);
                arm_timer(TIMER_EYE, left, Some(notice), mode, cx);
            } else {
                cancel_timer(TIMER_EYE, cx);
                cancel_timer(TIMER_EYE_REST, cx);
            }
        } else {
            cancel_timer(TIMER_EYE, cx);
            cancel_timer(TIMER_EYE_REST, cx);
        }
        for item in &self.custom_breaks {
            let id = item.timer_id();
            if item.enabled && !item.slot.is_due() {
                let notice = self.notice_for(&Target::Break(item.id.clone()), cfg, cx);
                let left = item.slot.remaining(now, item.interval_ms()).max(1);
                arm_timer(&id, left, Some(notice), mode, cx);
            } else {
                cancel_timer(&id, cx);
            }
        }
    }

    pub(crate) fn cancel_active_timers(&self, cx: &mut Cx<Act>) {
        cancel_timer(TIMER_SEDENTARY, cx);
        cancel_timer(TIMER_WATER, cx);
        cancel_timer(TIMER_EYE, cx);
        cancel_timer(TIMER_EYE_REST, cx);
        for item in &self.custom_breaks {
            cancel_timer(&item.timer_id(), cx);
        }
    }

    pub(crate) fn notice_for(&self, target: &Target, cfg: &Config, cx: &Cx<Act>) -> Notice {
        let action = |id: &str, label: String| fuyu_system_base::timer::Action {
            id: id.to_owned(),
            label,
        };
        let expires = should_reset_on_away(cfg).then(|| cfg.idle_reset_ms());
        match target {
            Target::Core(CoreKind::Sedentary) => Notice {
                title: cx.t("due.sedentaryTitle").to_owned(),
                body: cx.tf("due.sedentaryBody", &[("min", &cfg.sedentary_interval_minutes)]),
                actions: vec![
                    action(ACTION_DONE, cx.t("action.stoodUp").to_owned()),
                    action(ACTION_SNOOZE, cx.tf("action.snoozeSedentary", &[("min", &cfg.sedentary_snooze_minutes)])),
                ],
                sound: cfg.sound.then(|| SOUND_ID.to_owned()),
                repeat: u32::from(cfg.sound),
                snooze: false,
                expires_after_ms: expires,
            },
            Target::Core(CoreKind::Water) => Notice {
                title: cx.t("due.waterTitle").to_owned(),
                body: cx.tf("due.waterBody", &[("cups", &self.cups_today), ("goal", &cfg.water_goal_cups)]),
                actions: vec![
                    action(ACTION_DONE, cx.t("action.addCup").to_owned()),
                    action(ACTION_SNOOZE, cx.tf("action.snoozeWater", &[("min", &cfg.water_snooze_minutes)])),
                ],
                sound: cfg.sound.then(|| SOUND_ID.to_owned()),
                repeat: u32::from(cfg.sound),
                snooze: false,
                expires_after_ms: None,
            },
            Target::Core(CoreKind::Eye) => Notice {
                title: cx.t("due.eyeTitle").to_owned(),
                body: cx.tf("due.eyeBody", &[("sec", &cfg.eye_rest_seconds)]),
                actions: vec![
                    action(ACTION_START_REST, cx.t("action.startRest").to_owned()),
                    action(ACTION_DONE, cx.t("action.restDone").to_owned()),
                    action(ACTION_SNOOZE, cx.tf("action.snoozeEye", &[("min", &cfg.eye_snooze_minutes)])),
                ],
                sound: cfg.sound.then(|| SOUND_ID.to_owned()),
                repeat: u32::from(cfg.sound),
                snooze: false,
                expires_after_ms: expires,
            },
            Target::Break(id) => Notice {
                title: self.break_display_name(id, cx),
                body: self.break_prompt(id, cx),
                actions: vec![
                    action(ACTION_DONE, cx.t("action.dismiss").to_owned()),
                    action(ACTION_SNOOZE, cx.tf("action.snoozeBreak", &[("min", &BREAK_SNOOZE_MINUTES)])),
                ],
                sound: cfg.sound.then(|| SOUND_ID.to_owned()),
                repeat: u32::from(cfg.sound),
                snooze: false,
                expires_after_ms: expires,
            },
        }
    }

    pub(crate) fn play_chime_if_enabled(&mut self, cfg: &Config, cx: &mut Cx<Act>) {
        if !cfg.sound {
            return;
        }
        if self.chime_ready {
            self.start_chime_audio(cx);
            return;
        }
        let fs = cx.service::<FsV1>();
        let put = Put {
            path: CHIME_FILE.into(),
            content: Content::Bytes(fuyu_system_base::Bytes(gentle_chime_wav())),
        };
        cx.run(async move { fs.write(Caller::default(), put).await }, Act::ChimeWritten);
    }

    pub(crate) fn start_chime_audio(&self, cx: &mut Cx<Act>) {
        let dir = cx.data_dir().replace('\\', "/");
        let dir = dir.trim_end_matches('/');
        let path = if dir.is_empty() {
            CHIME_FILE.to_owned()
        } else {
            format!("{dir}/{CHIME_FILE}")
        };
        let audio = cx.service::<AudioV1>();
        let play = Play {
            id: SOUND_ID.into(),
            path,
            volume: 0.6,
            looping: false,
        };
        cx.run(async move { audio.play(Caller::default(), play).await }, Act::AudioDone);
    }

    pub(crate) fn on_due(&mut self, due: Due, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        let offset = self.current_offset(cx);
        if due.id == TIMER_MIDNIGHT {
            self.roll_day_if_needed(now, offset, cfg);
            self.arm_midnight(now, offset, cx);
            self.arm_all(now, cfg, ArmMode::Replace, cx);
            return;
        }
        if due.id == TIMER_EYE_REST {
            if self.eye_resting_until.is_some() {
                self.on_complete_eye_rest(now, cfg, cx);
            }
            return;
        }
        let Some(target) = Target::parse_timer_id(&due.id) else {
            return;
        };
        if self.is_paused() {
            return;
        }
        let late_ms = due.fired_ms.saturating_sub(due.due_ms).max(0) as u64;
        let missed_away = (due.missed || late_ms >= cfg.idle_reset_ms()) && should_reset_on_away(cfg);
        let mut rang = false;
        match target {
            Target::Core(CoreKind::Sedentary) if cfg.sedentary_enabled => {
                if missed_away {
                    self.sedentary.reset();
                    self.sedentary.resume(now);
                    let notice = self.notice_for(&Target::Core(CoreKind::Sedentary), cfg, cx);
                    arm_timer(TIMER_SEDENTARY, cfg.sedentary_interval_ms().max(1), Some(notice), ArmMode::Replace, cx);
                } else {
                    self.sedentary.mark_due(now, cfg.sedentary_interval_ms());
                    rang = true;
                }
            }
            Target::Core(CoreKind::Water) if is_water_active(self.cups_today, cfg) => {
                self.water.mark_due(now, cfg.water_interval_ms());
                rang = true;
            }
            Target::Core(CoreKind::Eye) if cfg.eye_enabled && self.eye_resting_until.is_none() => {
                if missed_away {
                    self.eye.reset();
                    self.eye.resume(now);
                    let notice = self.notice_for(&Target::Core(CoreKind::Eye), cfg, cx);
                    arm_timer(TIMER_EYE, cfg.eye_interval_ms().max(1), Some(notice), ArmMode::Replace, cx);
                } else {
                    self.eye.mark_due(now, cfg.eye_interval_ms());
                    rang = true;
                }
            }
            Target::Break(id) => {
                if let Some(pos) = self.custom_breaks.iter().position(|item| item.id == id && item.enabled) {
                    let interval = self.custom_breaks[pos].interval_ms();
                    let tid = self.custom_breaks[pos].timer_id();
                    if missed_away {
                        self.custom_breaks[pos].slot.reset();
                        self.custom_breaks[pos].slot.resume(now);
                        let notice = self.notice_for(&Target::Break(id), cfg, cx);
                        arm_timer(&tid, interval.max(1), Some(notice), ArmMode::Replace, cx);
                    } else {
                        self.custom_breaks[pos].slot.mark_due(now, interval);
                        rang = true;
                    }
                }
            }
            _ => {}
        }
        if rang {
            self.play_chime_if_enabled(cfg, cx);
        }
    }

    pub(crate) fn on_acted(&mut self, acted: Acted, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        if acted.action == ACTION_SNOOZE {
            self.on_snooze(&acted.id, now, cfg, cx);
            return;
        }
        let Some(target) = Target::parse_timer_id(&acted.id) else {
            return;
        };
        match (target, acted.action.as_str()) {
            (Target::Core(CoreKind::Sedentary), ACTION_DONE) => self.on_stand(now, cfg, cx),
            (Target::Core(CoreKind::Water), ACTION_DONE) => self.on_water(1, now, cfg, cx),
            (Target::Core(CoreKind::Eye), ACTION_START_REST) => self.on_start_eye_rest(now, cfg, cx),
            (Target::Core(CoreKind::Eye), ACTION_DONE) => self.on_complete_eye_rest(now, cfg, cx),
            (Target::Break(id), ACTION_DONE) => self.on_dismiss_break(&id, now, cfg, cx),
            _ => {}
        }
    }

    pub(crate) fn on_locked(&mut self, is_locked: bool, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        if self.locked == is_locked {
            return;
        }
        if is_locked {
            self.pause_all(now, cfg);
            self.locked = true;
            if should_reset_on_away(cfg) {
                self.reset_away_slots();
            }
            self.cancel_active_timers(cx);
        } else {
            self.locked = false;
            if !self.is_paused() {
                self.resume_enabled(now, cfg);
                self.arm_all(now, cfg, ArmMode::Replace, cx);
            }
        }
    }

    pub(crate) fn on_slept(&mut self, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        self.pause_all(now, cfg);
        self.sleeping_since = Some(now);
        self.cancel_active_timers(cx);
    }

    pub(crate) fn on_woke(&mut self, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        let slept_ms = self
            .sleeping_since
            .take()
            .map_or(0, |since| now.saturating_sub(since));
        let offset = self.current_offset(cx);
        self.roll_day_if_needed(now, offset, cfg);
        if should_reset_on_away(cfg) && slept_ms >= cfg.idle_reset_ms() {
            self.reset_away_slots();
        }
        if !self.is_paused() {
            self.resume_enabled(now, cfg);
            self.arm_all(now, cfg, ArmMode::Replace, cx);
        }
        self.arm_midnight(now, offset, cx);
    }

    pub(crate) fn on_clock(&mut self, info: Now, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        self.utc_offset_minutes = info.utc_offset_minutes;
        self.has_clock_offset = true;
        self.sedentary.clamp_clock_back(now);
        self.water.clamp_clock_back(now);
        self.eye.clamp_clock_back(now);
        for item in &mut self.custom_breaks {
            item.slot.clamp_clock_back(now);
        }
        self.roll_day_if_needed(now, info.utc_offset_minutes, cfg);
        self.arm_midnight(now, info.utc_offset_minutes, cx);
        self.arm_all(now, cfg, ArmMode::Replace, cx);
    }
}

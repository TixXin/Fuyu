mod bar;
pub mod chime;
pub mod model;
pub mod old;
pub mod page;
mod schedule;
pub mod settings;

use fuyu_contracts_island::{IslandV1, Settings as IslandSettings};
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::timer::{Acted, Due, Now, TimerV1};
use fuyu_system_data::fs::FsV1;
use fuyu_system_legacy::LegacyV1;
use fuyu_system_machine::power::{Locked, PowerV1};
use serde::{Deserialize, Serialize};

use crate::model::{
    BREAK_SNOOZE_MS, BreakIcon, BreakItem, CheckOutcome, CoreKind, MAX_BREAKS, MAX_CUPS,
    PauseReason, TIMER_EYE, TIMER_EYE_REST, TIMER_SEDENTARY, TIMER_WATER, Target, Tracker,
    clean_break_name, is_water_active, is_water_goal_met, local_day, parse_break_minutes,
    should_reset_on_away,
};
use crate::old::{OldData, rested_while_off};
use crate::page::{BREAK_MINUTES_INPUT, BREAK_NAME_INPUT};
use crate::schedule::{ArmMode, arm_timer, cancel_timer};
use crate::settings::Config;

pub const PAGE_MAIN: &str = "main";
pub const TRAIL_BAR: &str = "bar";
pub const WIDGET_SUMMARY: &str = "summary";
pub const SETTINGS_BREAKS: &str = "breaks";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BreakDraft {
    pub open: bool,
    pub name: String,
    pub minutes: String,
    pub icon: BreakIcon,
    pub error: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HealthReminders {
    pub day: u64,
    pub utc_offset_minutes: i32,
    pub sedentary: Tracker,
    pub water: Tracker,
    pub cups_today: u32,
    pub eye: Tracker,
    pub eye_resting_until: Option<u64>,
    pub stands_today: u32,
    pub eye_rests_today: u32,
    pub custom_breaks: Vec<BreakItem>,
    pub manual_paused: bool,
    pub last_active_ms: u64,
    pub next_break_seq: u64,
    pub imported: bool,
    #[serde(skip)]
    pub locked: bool,
    #[serde(skip)]
    pub sleeping_since: Option<u64>,
    #[serde(skip)]
    pub problem: String,
    #[serde(skip)]
    pub draft: BreakDraft,
    #[serde(skip)]
    pub on_bar: bool,
    #[serde(skip)]
    pub(crate) chime_ready: bool,
    #[serde(skip)]
    pub(crate) has_clock_offset: bool,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Stand,
    Water(i32),
    StartEyeRest,
    CompleteEyeRest,
    Snooze(String),
    DismissBreak(String),
    ToggleBreak(String),
    DeleteBreak(String),
    SetPaused(bool),
    OpenSettings,
    ClearProblem,
    ToggleAddBreak,
    DraftName,
    DraftMinutes,
    DraftIcon,
    SaveBreak,
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Acted(Acted),
    #[serde(skip)]
    Clock(Now),
    #[serde(skip)]
    GotNow(Result<Now, Failure>),
    #[serde(skip)]
    GotLocked(Result<Locked, Failure>),
    #[serde(skip)]
    Locked(bool),
    #[serde(skip)]
    Slept,
    #[serde(skip)]
    Woke,
    #[serde(skip)]
    TimerSet(Result<(), Failure>),
    #[serde(skip)]
    AudioDone(Result<(), Failure>),
    #[serde(skip)]
    ChimeWritten(Result<(), Failure>),
    #[serde(skip)]
    SettingsOpened(Result<(), Failure>),
    #[serde(skip)]
    Imported(Result<Option<OldData>, Failure>),
}

impl HealthReminders {
    pub fn pause_reason(&self) -> Option<PauseReason> {
        if self.manual_paused {
            Some(PauseReason::Manual)
        } else if self.locked {
            Some(PauseReason::Locked)
        } else if self.sleeping_since.is_some() {
            Some(PauseReason::Sleeping)
        } else {
            None
        }
    }

    pub fn is_paused(&self) -> bool {
        self.pause_reason().is_some()
    }

    pub fn active_due(&self, cfg: &Config) -> Vec<Target> {
        let mut due = Vec::new();
        if cfg.eye_enabled && self.eye.is_due() {
            due.push(Target::Core(CoreKind::Eye));
        }
        if cfg.sedentary_enabled && self.sedentary.is_due() {
            due.push(Target::Core(CoreKind::Sedentary));
        }
        if is_water_active(self.cups_today, cfg) && self.water.is_due() {
            due.push(Target::Core(CoreKind::Water));
        }
        for item in &self.custom_breaks {
            if item.enabled && item.slot.is_due() {
                due.push(Target::Break(item.id.clone()));
            }
        }
        due
    }

    pub fn next_upcoming(&self, cfg: &Config, now: u64) -> Option<(Target, u64)> {
        let mut best: Option<(Target, u64)> = None;
        let mut consider = |target: Target, left: u64| {
            if best.as_ref().is_none_or(|(_, prev)| left < *prev) {
                best = Some((target, left));
            }
        };
        if cfg.eye_enabled && !self.eye.is_due() {
            let left = self
                .eye_resting_until
                .filter(|u| *u > now)
                .map_or_else(|| self.eye.remaining(now, cfg.eye_interval_ms()), |u| u.saturating_sub(now));
            consider(Target::Core(CoreKind::Eye), left);
        }
        if cfg.sedentary_enabled && !self.sedentary.is_due() {
            consider(
                Target::Core(CoreKind::Sedentary),
                self.sedentary.remaining(now, cfg.sedentary_interval_ms()),
            );
        }
        if is_water_active(self.cups_today, cfg) && !self.water.is_due() {
            consider(
                Target::Core(CoreKind::Water),
                self.water.remaining(now, cfg.water_interval_ms()),
            );
        }
        for item in &self.custom_breaks {
            if item.enabled && !item.slot.is_due() {
                consider(Target::Break(item.id.clone()), item.slot.remaining(now, item.interval_ms()));
            }
        }
        best
    }

    pub fn break_display_name(&self, id: &str, env: &Env) -> String {
        let Some(item) = self.custom_breaks.iter().find(|item| item.id == id) else {
            return env.t("breaks.defaultBell").to_owned();
        };
        if item.name.trim().is_empty() {
            env.t(item.icon.default_name_key()).to_owned()
        } else {
            item.name.clone()
        }
    }

    pub fn break_prompt(&self, id: &str, env: &Env) -> String {
        let Some(item) = self.custom_breaks.iter().find(|item| item.id == id) else {
            return env.t("breaks.defaultBell").to_owned();
        };
        env.tf(item.icon.prompt_key(), &[("min", &item.minutes)])
    }

    pub(crate) fn current_offset(&self, env: &Env) -> i32 {
        if self.has_clock_offset || self.utc_offset_minutes != 0 {
            return self.utc_offset_minutes;
        }
        let diff = env.local_ms() as i128 - env.now_ms() as i128;
        (diff / 60_000) as i32
    }

    pub(crate) fn roll_day_if_needed(&mut self, now: u64, offset: i32, cfg: &Config) -> bool {
        let today = local_day(now, offset);
        if self.day == 0 {
            self.day = today;
            return false;
        }
        if self.day == today {
            return false;
        }
        self.day = today;
        self.sedentary.reset();
        self.water.reset();
        self.cups_today = 0;
        self.eye.reset();
        self.eye_resting_until = None;
        self.stands_today = 0;
        self.eye_rests_today = 0;
        for item in &mut self.custom_breaks {
            item.slot.reset();
        }
        if !self.is_paused() {
            self.resume_enabled(now, cfg);
        }
        true
    }

    pub(crate) fn pause_all(&mut self, now: u64, cfg: &Config) {
        self.sedentary.pause(now, cfg.sedentary_interval_ms());
        self.water.pause(now, cfg.water_interval_ms());
        self.eye.pause(now, cfg.eye_interval_ms());
        for item in &mut self.custom_breaks {
            let interval = item.interval_ms();
            item.slot.pause(now, interval);
        }
    }

    pub(crate) fn reset_away_slots(&mut self) {
        self.sedentary.reset();
        self.eye.reset();
        self.eye_resting_until = None;
        for item in &mut self.custom_breaks {
            item.slot.reset();
        }
    }

    pub(crate) fn resume_enabled(&mut self, now: u64, cfg: &Config) {
        if cfg.sedentary_enabled {
            self.sedentary.resume(now);
        }
        if is_water_active(self.cups_today, cfg) {
            self.water.resume(now);
        }
        if cfg.eye_enabled && self.eye_resting_until.is_none() {
            self.eye.resume(now);
        }
        for item in &mut self.custom_breaks {
            if item.enabled {
                item.slot.resume(now);
            }
        }
    }

    fn clear_disabled(&mut self, cfg: &Config, cx: &mut Cx<Act>) {
        if !cfg.sedentary_enabled {
            self.sedentary.reset();
            cancel_timer(TIMER_SEDENTARY, cx);
        }
        if !is_water_active(self.cups_today, cfg) {
            self.water.reset();
            cancel_timer(TIMER_WATER, cx);
        }
        if !cfg.eye_enabled {
            self.eye.reset();
            self.eye_resting_until = None;
            cancel_timer(TIMER_EYE, cx);
            cancel_timer(TIMER_EYE_REST, cx);
        }
        for item in &mut self.custom_breaks {
            if !item.enabled {
                item.slot.reset();
                cancel_timer(&item.timer_id(), cx);
            }
        }
    }

    fn finish_eye_rest_if_elapsed(&mut self, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        if let Some(until) = self.eye_resting_until
            && now >= until
        {
            self.on_complete_eye_rest(now, cfg, cx);
        }
    }

    fn reconcile(&mut self, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        if let Some(until) = self.eye_resting_until
            && now >= until
        {
            self.eye_resting_until = None;
            self.eye_rests_today = self.eye_rests_today.saturating_add(1);
            self.eye.reset();
            if cfg.eye_enabled && !self.is_paused() {
                self.eye.resume(now);
            }
        }
        if self.is_paused() {
            return;
        }
        let reset_away = should_reset_on_away(cfg);
        let threshold = cfg.idle_reset_ms();

        if cfg.sedentary_enabled {
            match self.sedentary.reconcile(now, cfg.sedentary_interval_ms()) {
                CheckOutcome::BecameDue => self.sedentary.mark_due(now, cfg.sedentary_interval_ms()),
                CheckOutcome::OverdueBy(gap) if reset_away && gap >= threshold => {
                    self.sedentary.reset();
                    self.sedentary.resume(now);
                }
                CheckOutcome::OverdueBy(_) => self.sedentary.mark_due(now, cfg.sedentary_interval_ms()),
                CheckOutcome::Nothing => self.sedentary.resume(now),
            }
        }
        if is_water_active(self.cups_today, cfg) {
            match self.water.reconcile(now, cfg.water_interval_ms()) {
                CheckOutcome::BecameDue | CheckOutcome::OverdueBy(_) => {
                    self.water.mark_due(now, cfg.water_interval_ms());
                }
                CheckOutcome::Nothing => self.water.resume(now),
            }
        }
        if cfg.eye_enabled && self.eye_resting_until.is_none() {
            match self.eye.reconcile(now, cfg.eye_interval_ms()) {
                CheckOutcome::BecameDue => self.eye.mark_due(now, cfg.eye_interval_ms()),
                CheckOutcome::OverdueBy(gap) if reset_away && gap >= threshold => {
                    self.eye.reset();
                    self.eye.resume(now);
                }
                CheckOutcome::OverdueBy(_) => self.eye.mark_due(now, cfg.eye_interval_ms()),
                CheckOutcome::Nothing => self.eye.resume(now),
            }
        }
        for item in &mut self.custom_breaks {
            if !item.enabled {
                continue;
            }
            let interval = item.interval_ms();
            match item.slot.reconcile(now, interval) {
                CheckOutcome::BecameDue => item.slot.mark_due(now, interval),
                CheckOutcome::OverdueBy(gap) if reset_away && gap >= threshold => {
                    item.slot.reset();
                    item.slot.resume(now);
                }
                CheckOutcome::OverdueBy(_) => item.slot.mark_due(now, interval),
                CheckOutcome::Nothing => item.slot.resume(now),
            }
        }
        self.clear_disabled(cfg, cx);
    }

    pub(crate) fn on_stand(&mut self, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        self.sedentary.reset();
        self.stands_today = self.stands_today.saturating_add(1);
        if cfg.sedentary_enabled && !self.is_paused() {
            self.sedentary.resume(now);
            let notice = self.notice_for(&Target::Core(CoreKind::Sedentary), cfg, cx);
            arm_timer(TIMER_SEDENTARY, cfg.sedentary_interval_ms().max(1), Some(notice), ArmMode::Replace, cx);
        } else {
            cancel_timer(TIMER_SEDENTARY, cx);
        }
    }

    pub(crate) fn on_water(&mut self, delta: i32, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        let next = if delta >= 0 {
            self.cups_today.saturating_add(delta as u32).min(MAX_CUPS)
        } else {
            self.cups_today.saturating_sub(delta.unsigned_abs())
        };
        self.cups_today = next;
        let goal_met = is_water_goal_met(self.cups_today, cfg);
        if delta > 0 || (cfg.water_quiet_after_goal && goal_met) {
            self.water.reset();
        }
        if is_water_active(self.cups_today, cfg) && !self.is_paused() {
            self.water.resume(now);
            let left = self.water.remaining(now, cfg.water_interval_ms()).max(1);
            let notice = self.notice_for(&Target::Core(CoreKind::Water), cfg, cx);
            arm_timer(TIMER_WATER, left, Some(notice), ArmMode::Replace, cx);
        } else {
            cancel_timer(TIMER_WATER, cx);
        }
    }

    pub(crate) fn on_start_eye_rest(&mut self, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        self.eye.reset();
        let rest_ms = cfg.eye_rest_ms();
        self.eye_resting_until = Some(now.saturating_add(rest_ms));
        cancel_timer(TIMER_EYE, cx);
        arm_timer(TIMER_EYE_REST, rest_ms.max(1), None, ArmMode::Replace, cx);
    }

    pub(crate) fn on_complete_eye_rest(&mut self, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        self.eye.reset();
        self.eye_resting_until = None;
        self.eye_rests_today = self.eye_rests_today.saturating_add(1);
        cancel_timer(TIMER_EYE_REST, cx);
        if cfg.eye_enabled && !self.is_paused() {
            self.eye.resume(now);
            let notice = self.notice_for(&Target::Core(CoreKind::Eye), cfg, cx);
            arm_timer(TIMER_EYE, cfg.eye_interval_ms().max(1), Some(notice), ArmMode::Replace, cx);
        } else {
            cancel_timer(TIMER_EYE, cx);
        }
    }

    pub(crate) fn on_dismiss_break(&mut self, id: &str, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        let Some(pos) = self.custom_breaks.iter().position(|item| item.id == id) else {
            return;
        };
        self.custom_breaks[pos].slot.reset();
        let enabled = self.custom_breaks[pos].enabled;
        let interval = self.custom_breaks[pos].interval_ms();
        let timer_id = self.custom_breaks[pos].timer_id();
        if enabled && !self.is_paused() {
            self.custom_breaks[pos].slot.resume(now);
            let notice = self.notice_for(&Target::Break(id.to_owned()), cfg, cx);
            arm_timer(&timer_id, interval.max(1), Some(notice), ArmMode::Replace, cx);
        } else {
            cancel_timer(&timer_id, cx);
        }
    }

    pub(crate) fn on_snooze(&mut self, timer_id: &str, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        let Some(target) = Target::parse_timer_id(timer_id) else {
            return;
        };
        match &target {
            Target::Core(CoreKind::Sedentary) if cfg.sedentary_enabled => {
                let snooze = cfg.sedentary_snooze_ms();
                self.sedentary.snooze(now, cfg.sedentary_interval_ms(), snooze);
                if !self.is_paused() {
                    let notice = self.notice_for(&target, cfg, cx);
                    arm_timer(TIMER_SEDENTARY, snooze.max(1), Some(notice), ArmMode::Replace, cx);
                }
            }
            Target::Core(CoreKind::Water) if is_water_active(self.cups_today, cfg) => {
                let snooze = cfg.water_snooze_ms();
                self.water.snooze(now, cfg.water_interval_ms(), snooze);
                if !self.is_paused() {
                    let notice = self.notice_for(&target, cfg, cx);
                    arm_timer(TIMER_WATER, snooze.max(1), Some(notice), ArmMode::Replace, cx);
                }
            }
            Target::Core(CoreKind::Eye) if cfg.eye_enabled => {
                let snooze = cfg.eye_snooze_ms();
                self.eye_resting_until = None;
                cancel_timer(TIMER_EYE_REST, cx);
                self.eye.snooze(now, cfg.eye_interval_ms(), snooze);
                if !self.is_paused() {
                    let notice = self.notice_for(&target, cfg, cx);
                    arm_timer(TIMER_EYE, snooze.max(1), Some(notice), ArmMode::Replace, cx);
                }
            }
            Target::Break(id) => {
                if let Some(pos) = self.custom_breaks.iter().position(|item| item.id == *id && item.enabled) {
                    let interval = self.custom_breaks[pos].interval_ms();
                    let tid = self.custom_breaks[pos].timer_id();
                    self.custom_breaks[pos].slot.snooze(now, interval, BREAK_SNOOZE_MS);
                    if !self.is_paused() {
                        let notice = self.notice_for(&target, cfg, cx);
                        arm_timer(&tid, BREAK_SNOOZE_MS, Some(notice), ArmMode::Replace, cx);
                    }
                }
            }
            _ => {}
        }
    }

    fn save_draft_break(&mut self, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        if self.custom_breaks.len() >= MAX_BREAKS {
            self.draft.error = cx.tf("breaks.full", &[("max", &MAX_BREAKS)]);
            return;
        }
        let Some(minutes) = parse_break_minutes(&self.draft.minutes) else {
            self.draft.error = cx.t("breaks.badMinutes").to_owned();
            return;
        };
        let name = clean_break_name(&self.draft.name);
        self.next_break_seq = self.next_break_seq.saturating_add(1);
        let id = format!("b{}", self.next_break_seq);
        let mut slot = Tracker::default();
        if !self.is_paused() {
            slot.resume(now);
        }
        let item = BreakItem {
            id: id.clone(),
            name,
            icon: self.draft.icon,
            minutes,
            enabled: true,
            slot,
        };
        let timer_id = item.timer_id();
        let interval = item.interval_ms();
        self.custom_breaks.push(item);
        if !self.is_paused() {
            let notice = self.notice_for(&Target::Break(id), cfg, cx);
            arm_timer(&timer_id, interval.max(1), Some(notice), ArmMode::Replace, cx);
        }
        self.draft = BreakDraft::default();
        if let Some(surface) = cx.surface().cloned() {
            cx.edit(&surface, BREAK_NAME_INPUT, Edit::Clear);
            cx.edit(&surface, BREAK_MINUTES_INPUT, Edit::Clear);
        }
    }

    fn toggle_break(&mut self, id: &str, enabled: bool, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        let Some(pos) = self.custom_breaks.iter().position(|item| item.id == id) else {
            return;
        };
        self.custom_breaks[pos].enabled = enabled;
        let timer_id = self.custom_breaks[pos].timer_id();
        if !enabled {
            self.custom_breaks[pos].slot.reset();
            cancel_timer(&timer_id, cx);
        } else if !self.is_paused() {
            self.custom_breaks[pos].slot.resume(now);
            let left = self.custom_breaks[pos].slot.remaining(now, self.custom_breaks[pos].interval_ms()).max(1);
            let notice = self.notice_for(&Target::Break(id.to_owned()), cfg, cx);
            arm_timer(&timer_id, left, Some(notice), ArmMode::Replace, cx);
        }
    }

    fn delete_break(&mut self, id: &str, cx: &mut Cx<Act>) {
        if let Some(pos) = self.custom_breaks.iter().position(|item| item.id == id) {
            let removed = self.custom_breaks.remove(pos);
            cancel_timer(&removed.timer_id(), cx);
        }
    }

    fn apply_old(&mut self, old: OldData, now: u64, cfg: &Config, cx: &mut Cx<Act>) {
        let offset = self.current_offset(cx);
        let today = local_day(now, offset);
        if let Some(st) = old.state
            && st.day == Some(today)
            && self.cups_today == 0
            && self.stands_today == 0
            && self.eye_rests_today == 0
        {
            self.cups_today = st.cups_today;
            self.stands_today = st.stands_today;
            self.eye_rests_today = st.eye_rests_today;
            self.manual_paused = self.manual_paused || st.manual_paused;
            let rested = rested_while_off(st.last_tick_at, now, st.idle_reset_minutes);
            self.water.elapsed_ms = st.water_elapsed_ms.min(cfg.water_interval_ms());
            if !rested {
                self.sedentary.elapsed_ms = st.sedentary_elapsed_ms.min(cfg.sedentary_interval_ms());
                self.eye.elapsed_ms = st.eye_elapsed_ms.min(cfg.eye_interval_ms());
            } else {
                self.sedentary.reset();
                self.eye.reset();
            }
        }
        for mut item in old.custom_breaks {
            if self.custom_breaks.len() >= MAX_BREAKS {
                break;
            }
            if self.custom_breaks.iter().any(|known| known.id == item.id) {
                continue;
            }
            if item.enabled && !self.is_paused() {
                item.slot.resume(now);
            }
            self.custom_breaks.push(item);
        }
        self.imported = true;
        if self.is_paused() {
            self.pause_all(now, cfg);
        }
        self.reconcile(now, cfg, cx);
        self.arm_all(now, cfg, ArmMode::Replace, cx);
    }
}

impl Plugin for HealthReminders {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        match surface.point {
            Point::Widget => page::widget_view(self, env),
            Point::Settings => page::breaks_settings_page(self, env),
            _ => page::main_page(self, env),
        }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::acted(), (), Act::Acted);
        cx.watch(TimerV1::clock(), (), Act::Clock);
        cx.watch(PowerV1::lock(), (), |()| Act::Locked(true));
        cx.watch(PowerV1::unlock(), (), |()| Act::Locked(false));
        cx.watch(PowerV1::sleep(), (), |()| Act::Slept);
        cx.watch(PowerV1::wake(), (), |()| Act::Woke);

        let now = cx.now_ms();
        let cfg = Config::from_env(cx);
        let offset = self.current_offset(cx);
        self.roll_day_if_needed(now, offset, &cfg);
        self.reconcile(now, &cfg, cx);
        self.last_active_ms = now;

        let power = cx.service::<PowerV1>();
        cx.run(async move { power.is_locked(Caller::default(), ()).await }, Act::GotLocked);
        let timer = cx.service::<TimerV1>();
        cx.run(async move { timer.now(Caller::default(), ()).await }, Act::GotNow);
        if !self.imported {
            let work = old::fetch(
                cx.service::<LegacyV1>(),
                cx.service::<FsV1>(),
                cx.service::<TimerV1>(),
            );
            cx.run(work, Act::Imported);
        }
        self.arm_midnight(now, offset, cx);
        self.arm_all(now, &cfg, ArmMode::IfMissing, cx);
        bar::sync_bar(self, cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        let cfg = Config::from_env(cx);
        let offset = self.current_offset(cx);
        if self.roll_day_if_needed(now, offset, &cfg) {
            self.arm_midnight(now, offset, cx);
            self.arm_all(now, &cfg, ArmMode::Replace, cx);
        }
        self.finish_eye_rest_if_elapsed(now, &cfg, cx);
        match act {
            Act::Stand => self.on_stand(now, &cfg, cx),
            Act::Water(delta) => self.on_water(delta, now, &cfg, cx),
            Act::StartEyeRest => self.on_start_eye_rest(now, &cfg, cx),
            Act::CompleteEyeRest => self.on_complete_eye_rest(now, &cfg, cx),
            Act::Snooze(id) => self.on_snooze(&id, now, &cfg, cx),
            Act::DismissBreak(id) => self.on_dismiss_break(&id, now, &cfg, cx),
            Act::ToggleBreak(id) => {
                let on: bool = cx.value().unwrap_or(false);
                self.toggle_break(&id, on, now, &cfg, cx);
            }
            Act::DeleteBreak(id) => self.delete_break(&id, cx),
            Act::SetPaused(paused) => {
                if self.manual_paused != paused {
                    if paused {
                        self.pause_all(now, &cfg);
                        self.manual_paused = true;
                        self.cancel_active_timers(cx);
                    } else {
                        self.manual_paused = false;
                        if !self.is_paused() {
                            self.resume_enabled(now, &cfg);
                            self.arm_all(now, &cfg, ArmMode::Replace, cx);
                        }
                    }
                }
            }
            Act::OpenSettings => {
                let island = cx.service::<IslandV1>();
                cx.run(
                    async move { island.settings(Caller::default(), IslandSettings::default()).await },
                    Act::SettingsOpened,
                );
            }
            Act::ClearProblem => self.problem.clear(),
            Act::ToggleAddBreak => {
                self.draft.open = !self.draft.open;
                self.draft.error.clear();
                if self.draft.open && self.draft.minutes.is_empty() {
                    self.draft.minutes = "30".into();
                }
            }
            Act::DraftName => {
                self.draft.name = cx.value().unwrap_or_default();
                self.draft.error.clear();
            }
            Act::DraftMinutes => {
                self.draft.minutes = cx.value().unwrap_or_default();
                self.draft.error.clear();
            }
            Act::DraftIcon => {
                let picked: Vec<String> = cx.value().unwrap_or_default();
                if let Some(first) = picked.first().and_then(|s| BreakIcon::parse(s)) {
                    self.draft.icon = first;
                }
            }
            Act::SaveBreak => {
                if let Some(submitted) = cx.value::<String>() {
                    self.draft.minutes = submitted;
                }
                self.save_draft_break(now, &cfg, cx);
            }
            Act::Due(due) => self.on_due(due, now, &cfg, cx),
            Act::Acted(acted) => self.on_acted(acted, now, &cfg, cx),
            Act::Clock(info) => self.on_clock(info, now, &cfg, cx),
            Act::GotNow(Ok(info)) => {
                if info.unix_ms != 0 || info.utc_offset_minutes != 0 {
                    self.utc_offset_minutes = info.utc_offset_minutes;
                    self.has_clock_offset = true;
                    self.roll_day_if_needed(now, info.utc_offset_minutes, &cfg);
                    self.arm_midnight(now, info.utc_offset_minutes, cx);
                }
            }
            Act::GotNow(Err(_)) => {}
            Act::GotLocked(Ok(state)) => self.on_locked(state.locked, now, &cfg, cx),
            Act::GotLocked(Err(_)) => {}
            Act::Locked(is_locked) => self.on_locked(is_locked, now, &cfg, cx),
            Act::Slept => self.on_slept(now, &cfg, cx),
            Act::Woke => self.on_woke(now, &cfg, cx),
            Act::TimerSet(Ok(())) => {}
            Act::TimerSet(Err(failure)) => {
                self.problem = cx.tf("problem.timer", &[("why", &failure.message)]);
            }
            Act::ChimeWritten(Ok(())) => {
                self.chime_ready = true;
                self.start_chime_audio(cx);
            }
            Act::ChimeWritten(Err(failure)) => {
                self.problem = cx.tf("problem.audio", &[("why", &failure.message)]);
            }
            Act::AudioDone(Ok(())) => {}
            Act::AudioDone(Err(failure)) => {
                self.problem = cx.tf("problem.audio", &[("why", &failure.message)]);
            }
            Act::SettingsOpened(Ok(())) => {}
            Act::SettingsOpened(Err(failure)) => {
                self.problem = cx.tf("problem.settings", &[("why", &failure.message)]);
            }
            Act::Imported(Ok(Some(data))) if !self.imported => self.apply_old(data, now, &cfg, cx),
            Act::Imported(Ok(_)) => {}
            Act::Imported(Err(_)) => {
                self.problem = cx.t("problem.importFailed").to_owned();
            }
        }
        self.last_active_ms = now;
        bar::sync_bar(self, cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "drink" => cx.post(Act::Water(1)),
            "stand" => cx.post(Act::Stand),
            "eyeRestDone" => cx.post(Act::CompleteEyeRest),
            "togglePause" => cx.post(Act::SetPaused(!self.manual_paused)),
            _ => {}
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        let cfg = Config::from_env(cx);
        self.clear_disabled(&cfg, cx);
        self.reconcile(now, &cfg, cx);
        self.arm_all(now, &cfg, ArmMode::Replace, cx);
        bar::sync_bar(self, cx);
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        self.last_active_ms = cx.now_ms();
    }
}

fuyu_plugin::export!(HealthReminders);

pub mod cards;
pub mod days;
pub mod model;
pub mod old;
pub mod sun;

use std::collections::{BTreeMap, BTreeSet};

use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::timer::{At, Cancel, Due, Every, Now, TimerV1};
use fuyu_system_legacy::LegacyV1;
use serde::{Deserialize, Serialize};

use crate::days::{MINUTE_MS, day_key_from_days, local_clock, next_boundary_utc_ms, parse_day_key};
use crate::model::{
    DEFAULT_WATER_GOAL, HABIT_NAME_MAX, MAX_HABITS, NOTE_MAX, add_cup_in_map, clean_water_goal,
    next_water_goal, prune_recent, toggle_habit_in_map, truncate_chars, without_habit,
};
use crate::old::{FetchOutcome, OldDaily};
use crate::sun::is_city_id;

pub const PLUGIN_ID: &str = "@fuyu/daily-widgets";
pub const WIDGET_TODAY: &str = "today";
pub const WIDGET_WATER: &str = "water";
pub const WIDGET_HABITS: &str = "habits";
pub const WIDGET_STREAK: &str = "streak";
pub const WIDGET_NOTE: &str = "note";
pub const WIDGET_SUN: &str = "sun";
pub const WIDGET_YEAR: &str = "year-progress";

pub const BOUNDARY_TIMER: &str = "boundary";
pub const MINUTE_TIMER: &str = "minute";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    LegacyIncomplete,
    LegacyFailed(String),
    LegacyDamaged,
    HabitsLimit,
    HabitsKeepOne,
    HabitTooLong,
    NoteTooLong,
}

#[derive(Default)]
pub struct Screen {
    pub editing_habits: bool,
    pub problem: Option<Problem>,
    pub offset_min: Option<i32>,
    pub minute_running: bool,
    pub importing: bool,
    pub unsaved: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct DailyWidgets {
    pub water: BTreeMap<String, u32>,
    pub habits: BTreeMap<String, Vec<u8>>,
    pub checkins: BTreeSet<String>,
    pub note: String,
    pub habit_names: Option<Vec<String>>,
    pub sun_city: Option<String>,
    pub water_goal: u32,
    pub water_goal_touched: bool,
    pub sun_city_touched: bool,
    pub imported: bool,
    #[serde(skip)]
    pub screen: Screen,
}

impl Default for DailyWidgets {
    fn default() -> Self {
        Self {
            water: BTreeMap::new(),
            habits: BTreeMap::new(),
            checkins: BTreeSet::new(),
            note: String::new(),
            habit_names: None,
            sun_city: None,
            water_goal: DEFAULT_WATER_GOAL,
            water_goal_touched: false,
            sun_city_touched: false,
            imported: false,
            screen: Screen::default(),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    AddCup,
    RemoveCup,
    CycleWaterGoal,
    ToggleHabit { day: String, habit: u8 },
    EditHabits(bool),
    SubmitHabit(u8),
    AddHabit,
    RenameHabit(u8),
    RemoveHabit(u8),
    ToggleCheckin,
    SetNote,
    ClearNote,
    PickSunCity(Option<String>),
    RetryImport,
    DismissProblem,
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Clock(Now),
    #[serde(skip)]
    Imported(Result<FetchOutcome, Failure>),
}

impl DailyWidgets {
    pub fn goal(&self) -> u32 {
        clean_water_goal(self.water_goal)
    }

    pub fn cups_on(&self, day: &str) -> u32 {
        self.water.get(day).copied().unwrap_or(0)
    }

    pub fn is_habit_done(&self, day: &str, habit: u8) -> bool {
        self.habits
            .get(day)
            .is_some_and(|done| done.contains(&habit))
    }

    pub fn raw_habit_names(&self, env: &Env) -> Vec<String> {
        if let Some(names) = &self.habit_names
            && !names.is_empty()
        {
            return names.iter().take(MAX_HABITS).cloned().collect();
        }
        vec![
            env.t("habits.default1").to_owned(),
            env.t("habits.default2").to_owned(),
            env.t("habits.default3").to_owned(),
        ]
    }

    pub fn shown_habit_names(&self, env: &Env) -> Vec<String> {
        self.raw_habit_names(env)
            .into_iter()
            .enumerate()
            .map(|(at, name)| {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    env.tf("habits.fallback", &[("index", &(at + 1))])
                } else {
                    trimmed.to_owned()
                }
            })
            .collect()
    }

    pub fn utc_offset_minutes(&self, env: &Env) -> i32 {
        self.screen.offset_min.unwrap_or_else(|| {
            let diff = env.local_ms() as i128 - env.now_ms() as i128;
            (diff / i128::from(MINUTE_MS)) as i32
        })
    }

    pub fn local_ms(&self, env: &Env) -> i64 {
        (env.now_ms() as i64).saturating_add(i64::from(self.utc_offset_minutes(env)) * MINUTE_MS)
    }

    fn today_days(&self, env: &Env) -> i64 {
        local_clock(self.local_ms(env)).0
    }

    fn sanitize(&mut self, today_days: i64) {
        self.water_goal = clean_water_goal(self.water_goal);
        if self.sun_city.as_deref().is_some_and(|city| !is_city_id(city)) {
            self.sun_city = None;
        }
        if let Some(names) = &mut self.habit_names {
            names.truncate(MAX_HABITS);
            for name in names.iter_mut() {
                *name = truncate_chars(name, HABIT_NAME_MAX).0;
            }
            if names.is_empty() {
                self.habit_names = None;
            }
        }
        self.note = truncate_chars(&self.note, NOTE_MAX).0;
        self.checkins.retain(|day| parse_day_key(day).is_some());
        prune_recent(&mut self.water, today_days);
        prune_recent(&mut self.habits, today_days);
    }

    fn schedule_boundary(&self, cx: &mut Cx<Act>) {
        let at_ms = next_boundary_utc_ms(cx.now_ms(), self.utc_offset_minutes(cx));
        let request = At {
            id: BOUNDARY_TIMER.to_owned(),
            at_ms,
            notice: None,
        };
        let timer = cx.service::<TimerV1>();
        cx.send(async move { timer.at(Caller::default(), request).await });
    }

    fn sync_minute_timer(&mut self, cx: &mut Cx<Act>) {
        let wanted = cx.is_visible(&Surface::new(Point::Widget, WIDGET_SUN))
            || cx.is_visible(&Surface::new(Point::Widget, WIDGET_YEAR));
        if wanted == self.screen.minute_running {
            return;
        }
        self.screen.minute_running = wanted;
        let timer = cx.service::<TimerV1>();
        if wanted {
            let every = Every {
                id: MINUTE_TIMER.to_owned(),
                millis: 60_000,
            };
            cx.send(async move { timer.every(Caller::default(), every).await });
        } else {
            let cancel = Cancel {
                id: MINUTE_TIMER.to_owned(),
            };
            cx.send(async move { timer.cancel(Caller::default(), cancel).await.map(drop) });
        }
    }

    fn request_import(&mut self, cx: &mut Cx<Act>) {
        if self.imported || self.screen.importing {
            return;
        }
        self.screen.importing = true;
        let work = old::fetch(cx.service::<LegacyV1>(), cx.service::<TimerV1>());
        cx.run(work, Act::Imported);
    }

    fn apply_old(&mut self, data: OldDaily, large: bool, cx: &mut Cx<Act>) {
        let today_days = self.today_days(cx);
        for (day, cups) in data.water {
            self.water.entry(day).or_insert(cups);
        }
        for (day, list) in data.habits {
            let entry = self.habits.entry(day).or_default();
            entry.extend(list);
            entry.sort_unstable();
            entry.dedup();
        }
        self.checkins.extend(data.checkins);
        if self.note.is_empty() && !data.note.is_empty() {
            self.note = data.note;
        }
        if self.habit_names.is_none() && data.habit_names.is_some() {
            self.habit_names = data.habit_names;
        }
        if !self.sun_city_touched && self.sun_city.is_none() && data.sun_city.is_some() {
            self.sun_city = data.sun_city;
        }
        if !self.water_goal_touched {
            self.water_goal = clean_water_goal(data.water_goal);
        }
        self.imported = true;
        self.screen.problem = None;
        self.sanitize(today_days);
        if large {
            cx.start_afresh(true);
        }
    }

    fn clear_edit_problem(&mut self) {
        if matches!(
            self.screen.problem,
            Some(
                Problem::HabitsLimit
                    | Problem::HabitsKeepOne
                    | Problem::HabitTooLong
                    | Problem::NoteTooLong
            )
        ) {
            self.screen.problem = None;
        }
    }

    fn rename_habit(&mut self, at: u8, typed: String, cx: &mut Cx<Act>) {
        let mut names = self.raw_habit_names(cx);
        if let Some(slot) = names.get_mut(at as usize) {
            let (clean, truncated) = truncate_chars(&typed, HABIT_NAME_MAX);
            *slot = clean.clone();
            self.habit_names = Some(names);
            if truncated {
                self.screen.problem = Some(Problem::HabitTooLong);
                if let Some(surface) = cx.surface().cloned() {
                    cx.edit(&surface, &format!("habit-{at}"), Edit::Set(clean));
                }
            } else {
                self.clear_edit_problem();
            }
        }
    }

    fn sync_habit_inputs(&self, cx: &mut Cx<Act>) {
        let surface = Surface::new(Point::Widget, WIDGET_HABITS);
        for (at, name) in self.raw_habit_names(cx).into_iter().enumerate() {
            cx.edit(&surface, &format!("habit-{at}"), Edit::Set(name));
        }
    }
}

impl Plugin for DailyWidgets {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::clock(), (), Act::Clock);
        let today = self.today_days(cx);
        self.sanitize(today);
        self.schedule_boundary(cx);
        self.request_import(cx);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if !visible && surface.point == Point::Widget && surface.id == WIDGET_HABITS {
            self.screen.editing_habits = false;
            self.clear_edit_problem();
        }
        self.sync_minute_timer(cx);
    }

    fn state_saved(&mut self, saved: bool, _cx: &mut Cx<Act>) {
        self.screen.unsaved = !saved;
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        cards::render(self, &surface.id, env)
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let today_days = self.today_days(cx);
        let today_key = day_key_from_days(today_days);
        match act {
            Act::AddCup => {
                self.clear_edit_problem();
                prune_recent(&mut self.water, today_days);
                add_cup_in_map(&mut self.water, &today_key, 1);
            }
            Act::RemoveCup => {
                self.clear_edit_problem();
                prune_recent(&mut self.water, today_days);
                add_cup_in_map(&mut self.water, &today_key, -1);
            }
            Act::CycleWaterGoal => {
                self.clear_edit_problem();
                self.water_goal = next_water_goal(self.goal());
                self.water_goal_touched = true;
            }
            Act::ToggleHabit { day, habit } => {
                self.clear_edit_problem();
                let count = self.raw_habit_names(cx).len();
                if let Some(day_num) = parse_day_key(&day)
                    && day_num <= today_days
                    && (habit as usize) < count
                {
                    prune_recent(&mut self.habits, today_days);
                    toggle_habit_in_map(&mut self.habits, &day, habit);
                }
            }
            Act::EditHabits(editing) => {
                self.clear_edit_problem();
                self.screen.editing_habits = editing;
            }
            Act::SubmitHabit(at) => {
                let typed: String = cx.value().unwrap_or_default();
                self.rename_habit(at, typed, cx);
                self.screen.editing_habits = false;
            }
            Act::AddHabit => {
                let mut names = self.raw_habit_names(cx);
                if names.len() >= MAX_HABITS {
                    self.screen.problem = Some(Problem::HabitsLimit);
                } else {
                    self.clear_edit_problem();
                    names.push(String::new());
                    self.habit_names = Some(names);
                    self.screen.editing_habits = true;
                }
            }
            Act::RenameHabit(at) => {
                let typed: String = cx.value().unwrap_or_default();
                self.rename_habit(at, typed, cx);
            }
            Act::RemoveHabit(at) => {
                let mut names = self.raw_habit_names(cx);
                if names.len() <= 1 {
                    self.screen.problem = Some(Problem::HabitsKeepOne);
                } else if (at as usize) < names.len() {
                    self.clear_edit_problem();
                    names.remove(at as usize);
                    self.habit_names = Some(names);
                    without_habit(&mut self.habits, at);
                    self.sync_habit_inputs(cx);
                }
            }
            Act::ToggleCheckin => {
                self.clear_edit_problem();
                if !self.checkins.remove(&today_key) {
                    self.checkins.insert(today_key);
                }
            }
            Act::SetNote => {
                let typed: String = cx.value().unwrap_or_default();
                let (clean, truncated) = truncate_chars(&typed, NOTE_MAX);
                self.note = clean.clone();
                if truncated {
                    self.screen.problem = Some(Problem::NoteTooLong);
                    if let Some(surface) = cx.surface().cloned() {
                        cx.edit(&surface, "note", Edit::Set(clean));
                    }
                } else {
                    self.clear_edit_problem();
                }
            }
            Act::ClearNote => {
                self.clear_edit_problem();
                self.note.clear();
                let surface = cx
                    .surface()
                    .cloned()
                    .unwrap_or_else(|| Surface::new(Point::Widget, WIDGET_NOTE));
                cx.edit(&surface, "note", Edit::Clear);
            }
            Act::PickSunCity(city) => {
                self.clear_edit_problem();
                self.sun_city = city.filter(|id| is_city_id(id));
                self.sun_city_touched = true;
            }
            Act::RetryImport => {
                self.screen.problem = None;
                self.request_import(cx);
            }
            Act::DismissProblem => {
                self.screen.problem = None;
            }
            Act::Due(due) if due.id == BOUNDARY_TIMER => {
                prune_recent(&mut self.water, today_days);
                prune_recent(&mut self.habits, today_days);
                self.schedule_boundary(cx);
            }
            Act::Due(_) => {}
            Act::Clock(now) => {
                self.screen.offset_min = Some(now.utc_offset_minutes);
                let shifted_today = self.today_days(cx);
                prune_recent(&mut self.water, shifted_today);
                prune_recent(&mut self.habits, shifted_today);
                self.schedule_boundary(cx);
            }
            Act::Imported(result) => {
                self.screen.importing = false;
                if self.imported {
                    return;
                }
                match result {
                    Ok(FetchOutcome::Clean) => {
                        self.imported = true;
                        self.screen.problem = None;
                    }
                    Ok(FetchOutcome::Incomplete) => {
                        self.screen.problem = Some(Problem::LegacyIncomplete);
                    }
                    Ok(FetchOutcome::Damaged) => {
                        self.screen.problem = Some(Problem::LegacyDamaged);
                    }
                    Ok(FetchOutcome::Loaded { data, large }) => {
                        self.apply_old(*data, large, cx);
                    }
                    Err(failure) if failure.code == "not-ready" => {}
                    Err(failure) => {
                        self.screen.problem = Some(Problem::LegacyFailed(failure.message));
                    }
                }
            }
        }
    }
}

fuyu_plugin::export!(DailyWidgets);

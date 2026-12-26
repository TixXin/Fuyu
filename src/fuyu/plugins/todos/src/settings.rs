use fuyu_contracts_planner::todos::Priority;
use fuyu_plugin::Env;

use crate::day;
use crate::item::{clean_project, priority_from};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    #[default]
    Off,
    Weak,
    Strong,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DueScope {
    Off,
    #[default]
    High,
    HighMedium,
    All,
}

impl DueScope {
    pub fn takes(self, priority: Option<Priority>) -> bool {
        match self {
            Self::Off => false,
            Self::High => priority == Some(Priority::High),
            Self::HighMedium => matches!(priority, Some(Priority::High | Priority::Medium)),
            Self::All => true,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Rules {
    pub carry_over: bool,
    pub insert_top: bool,
    pub inline_syntax: bool,
    pub day_start: u32,
    pub keep_days: i32,
    pub auto_complete: bool,
    pub holiday_aware: bool,
    pub default_project: Option<String>,
    pub default_priority: Option<Priority>,
    pub timed: bool,
    pub approaching_minutes: i64,
    pub overdue_minutes: i64,
    pub deadline: bool,
    pub approaching_days: i32,
    pub overdue_days: i32,
    pub approaching_level: Level,
    pub due_level: Level,
    pub overdue_level: Level,
    pub due_scope: DueScope,
    pub wrap_up: Option<(u32, u32)>,
}

fn level(env: &Env, key: &str, fallback: Level) -> Level {
    match env.setting::<String>(key).as_str() {
        "off" => Level::Off,
        "weak" => Level::Weak,
        "strong" => Level::Strong,
        _ => fallback,
    }
}

fn one_of(env: &Env, key: &str, allowed: &[i64], fallback: i64) -> i64 {
    let text: String = env.setting(key);
    let found = text.parse().unwrap_or_else(|_| env.setting::<i64>(key));
    if allowed.contains(&found) { found } else { fallback }
}

impl Rules {
    pub fn read(env: &Env) -> Self {
        let minutes = [5, 10, 15, 30, 60];
        let days = [1, 2, 3, 7];
        let few = |value: i64| i32::try_from(value).unwrap_or(1);
        Self {
            carry_over: env.setting("carryOverIncompleteTodos"),
            insert_top: env.setting::<String>("insertPosition") == "top",
            inline_syntax: env.setting("inlineSyntax"),
            day_start: u32::try_from(one_of(env, "dayStartHour", &[0, 2, 3, 4, 5, 6], 0)).unwrap_or(0),
            keep_days: few(one_of(env, "archiveRetentionDays", &[0, 90, 180, 365], 0)),
            auto_complete: env.setting("autoCompleteFromSubtasks"),
            holiday_aware: env.setting("recurrenceHolidayAware"),
            default_project: clean_project(&env.setting::<String>("defaultProject")),
            default_priority: priority_from(&env.setting::<String>("defaultPriority")),
            timed: env.setting("timedReminderEnabled"),
            approaching_minutes: one_of(env, "timedApproachingMinutes", &minutes, 15),
            overdue_minutes: one_of(env, "timedOverdueMinutes", &minutes, 15),
            deadline: env.setting("deadlineReminderEnabled"),
            approaching_days: few(one_of(env, "deadlineApproachingDays", &days, 1)),
            overdue_days: few(one_of(env, "deadlineOverdueDays", &days, 1)),
            approaching_level: level(env, "approachingAlertLevel", Level::Weak),
            due_level: level(env, "dueAlertLevel", Level::Strong),
            overdue_level: level(env, "overdueAlertLevel", Level::Weak),
            due_scope: match env.setting::<String>("dueReminderScope").as_str() {
                "off" => DueScope::Off,
                "highMedium" => DueScope::HighMedium,
                "all" => DueScope::All,
                _ => DueScope::High,
            },
            wrap_up: env
                .setting::<bool>("wrapUpReminderEnabled")
                .then(|| day::clock(&env.setting::<String>("wrapUpReminderTime")).unwrap_or((18, 0))),
        }
    }
}

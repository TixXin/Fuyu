use fuyu_plugin::view::{Control, Field, Node, Opt, Section, Size, Tone, button, column, form, row, text};
use fuyu_plugin::Env;
use serde_json::Value;

use crate::day;
use crate::labels::{is_zh, ordinal};
use crate::lunar::{self, LUNAR_MAX_YEAR, LUNAR_MIN_YEAR, LunarDate};
use crate::model::{
    Calendar, CountdownItem, DraftInput, Kind, MAX_ITEMS, RepeatMode, RepeatRule, clean_weekdays, next_by_rule,
};
use crate::{Act, Countdown};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormDraft {
    pub editing_id: Option<String>,
    pub title: String,
    pub date: String,
    pub calendar: Calendar,
    pub lunar: LunarDate,
    pub kind: Kind,
    pub repeat: RepeatMode,
    pub weekdays: Vec<u8>,
    pub error: Option<String>,
    pub default_date: String,
}

impl FormDraft {
    pub fn blank(today: &str) -> Self {
        let default_date = day::add(today, 7);
        let fallback_year = day::parts(today).map_or(2027, |(y, _, _)| y).clamp(LUNAR_MIN_YEAR, LUNAR_MAX_YEAR);
        let lunar = lunar::solar_to_lunar(&default_date).unwrap_or(LunarDate { year: fallback_year, month: 1, day: 1, leap: false });
        Self {
            editing_id: None,
            title: String::new(),
            date: default_date.clone(),
            calendar: Calendar::Solar,
            lunar,
            kind: Kind::Countdown,
            repeat: RepeatMode::None,
            weekdays: Vec::new(),
            error: None,
            default_date,
        }
    }

    pub fn from_item(item: &CountdownItem, today: &str) -> Self {
        let fallback_year = day::parts(today).map_or(2027, |(y, _, _)| y).clamp(LUNAR_MIN_YEAR, LUNAR_MAX_YEAR);
        let lunar = item
            .lunar
            .or_else(|| lunar::solar_to_lunar(&item.date))
            .unwrap_or(LunarDate { year: fallback_year, month: 1, day: 1, leap: false });
        let weekdays = match &item.repeat_rule {
            Some(RepeatRule::Week { weekdays }) => weekdays.clone(),
            _ => Vec::new(),
        };
        Self {
            editing_id: Some(item.id.clone()),
            title: item.title.clone(),
            date: item.date.clone(),
            calendar: item.calendar,
            lunar,
            kind: item.kind,
            repeat: item.repeat_mode(),
            weekdays,
            error: None,
            default_date: day::add(today, 7),
        }
    }

    pub fn update_lunar(&mut self, year: i32, month: u32, day_num: u32, leap: bool) {
        let year = year.clamp(LUNAR_MIN_YEAR, LUNAR_MAX_YEAR);
        let month = month.clamp(1, 12);
        let leap = leap && lunar::leap_month(year) == month;
        let max_days = lunar::month_days(year, month, leap).max(29);
        let clamped = LunarDate { year, month, day: day_num.clamp(1, max_days), leap };
        self.lunar = clamped;
        if let Some(solar) = lunar::lunar_to_solar(clamped.year, clamped.month, clamped.day, clamped.leap, true) {
            self.date = solar;
        }
        self.error = None;
    }

    pub fn switch_calendar(&mut self, next: Calendar, env: &Env) {
        if next == self.calendar {
            return;
        }
        if next == Calendar::Lunar {
            if matches!(self.repeat, RepeatMode::Month | RepeatMode::Week) {
                self.error = Some(env.t("repeat.solarOnly").to_owned());
                return;
            }
            match lunar::solar_to_lunar(&self.date) {
                Some(converted) => {
                    self.lunar = converted;
                    self.calendar = Calendar::Lunar;
                    self.error = None;
                }
                None => {
                    self.error = Some(env.t("form.lunarRange").to_owned());
                }
            }
        } else {
            if let Some(solar) = lunar::lunar_to_solar(self.lunar.year, self.lunar.month, self.lunar.day, self.lunar.leap, false) {
                self.date = solar;
            }
            self.calendar = Calendar::Solar;
            self.error = None;
        }
    }

    pub fn switch_repeat(&mut self, next: RepeatMode, today: &str, env: &Env) {
        if self.calendar == Calendar::Lunar && matches!(next, RepeatMode::Month | RepeatMode::Week) {
            self.error = Some(env.t("repeat.solarOnly").to_owned());
            return;
        }
        self.repeat = next;
        self.error = None;
        if next == RepeatMode::Week {
            if self.editing_id.is_none() && self.date == self.default_date {
                self.date = today.to_owned();
            }
            if self.weekdays.is_empty() {
                let base = if day::valid(&self.date) { self.date.as_str() } else { today };
                self.weekdays = vec![day::weekday_sun0(base)];
            }
        }
    }

    pub fn repeat_rule(&self) -> Option<RepeatRule> {
        if self.calendar == Calendar::Lunar {
            return None;
        }
        match self.repeat {
            RepeatMode::Month => Some(RepeatRule::Month),
            RepeatMode::Week => {
                let cleaned = clean_weekdays(&self.weekdays);
                (!cleaned.is_empty()).then_some(RepeatRule::Week { weekdays: cleaned })
            }
            RepeatMode::None | RepeatMode::Year => None,
        }
    }

    pub fn solar_preview(&self) -> Option<String> {
        if self.calendar != Calendar::Lunar {
            return None;
        }
        lunar::lunar_to_solar(self.lunar.year, self.lunar.month, self.lunar.day, self.lunar.leap, true)
    }

    pub fn can_submit(&self, full: bool) -> bool {
        if full && self.editing_id.is_none() {
            return false;
        }
        if self.title.trim().is_empty() {
            return false;
        }
        if self.calendar == Calendar::Lunar && self.solar_preview().is_none() {
            return false;
        }
        if self.calendar == Calendar::Solar && !day::valid(&self.date) {
            return false;
        }
        if self.repeat == RepeatMode::Week && self.repeat_rule().is_none() {
            return false;
        }
        true
    }

    pub fn to_input(&self) -> DraftInput {
        let date = if self.calendar == Calendar::Lunar {
            self.solar_preview().unwrap_or_else(|| self.date.clone())
        } else {
            self.date.clone()
        };
        let rule = if self.calendar == Calendar::Lunar {
            None
        } else {
            match self.repeat {
                RepeatMode::Month => Some(RepeatRule::Month),
                RepeatMode::Week => Some(RepeatRule::Week { weekdays: clean_weekdays(&self.weekdays) }),
                RepeatMode::None | RepeatMode::Year => None,
            }
        };
        DraftInput {
            title: self.title.clone(),
            date,
            calendar: self.calendar,
            lunar: (self.calendar == Calendar::Lunar).then_some(self.lunar),
            kind: self.kind,
            repeat: self.repeat == RepeatMode::Year,
            repeat_rule: rule,
        }
    }

    pub fn apply_field(&mut self, field: &str, value: Option<Value>, today: &str, env: &Env) -> Option<FieldAction> {
        match field {
            "title" => {
                self.title = value.and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
                self.error = None;
            }
            "calendar" => {
                let next = match value.as_ref().and_then(Value::as_str) {
                    Some("lunar") => Calendar::Lunar,
                    _ => Calendar::Solar,
                };
                self.switch_calendar(next, env);
            }
            "date" => {
                let next = value.and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
                if !next.is_empty() {
                    self.date = next;
                }
                self.error = None;
            }
            "lunar_year" => {
                if let Some(y) = value.and_then(|v| v.as_f64()) {
                    self.update_lunar(y.round() as i32, self.lunar.month, self.lunar.day, self.lunar.leap);
                }
            }
            "lunar_month" => {
                if let Some(raw) = value.as_ref().and_then(Value::as_str) {
                    let leap = raw.ends_with('L');
                    let digits = raw.trim_end_matches('L');
                    if let Ok(month) = digits.parse::<u32>() {
                        self.update_lunar(self.lunar.year, month, self.lunar.day, leap);
                    }
                }
            }
            "lunar_day" => {
                if let Some(raw) = value.as_ref().and_then(Value::as_str)
                    && let Ok(day_num) = raw.parse::<u32>()
                {
                    self.update_lunar(self.lunar.year, self.lunar.month, day_num, self.lunar.leap);
                }
            }
            "kind" => {
                self.kind = match value.as_ref().and_then(Value::as_str) {
                    Some("anniversary") => Kind::Anniversary,
                    _ => Kind::Countdown,
                };
                self.error = None;
            }
            "repeat" => {
                let next = match value.as_ref().and_then(Value::as_str) {
                    Some("year") => RepeatMode::Year,
                    Some("month") => RepeatMode::Month,
                    Some("week") => RepeatMode::Week,
                    _ => RepeatMode::None,
                };
                self.switch_repeat(next, today, env);
            }
            "weekdays" => {
                let days: Vec<u8> = value
                    .and_then(|v| v.as_array().cloned())
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|v| v.as_u64().and_then(|n| u8::try_from(n).ok()))
                    .filter(|&d| (1..=7).contains(&d))
                    .map(day::mon1_to_sun0)
                    .collect();
                self.weekdays = clean_weekdays(&days);
                self.error = None;
            }
            "bg_path" => {
                let picked = value.and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
                if let Some(id) = self.editing_id.clone() {
                    if picked.is_empty() {
                        return Some(FieldAction::ClearBg(id));
                    }
                    return Some(FieldAction::PickBg(id, picked));
                }
            }
            "bg_clear" => {
                if let Some(id) = self.editing_id.clone() {
                    return Some(FieldAction::ClearBg(id));
                }
            }
            _ => {}
        }
        None
    }
}

pub enum FieldAction {
    PickBg(String, String),
    ClearBg(String),
}

fn repeat_hint(draft: &FormDraft, today: &str, env: &Env) -> Option<(String, Tone)> {
    if draft.calendar == Calendar::Lunar {
        return Some((env.t("repeat.solarOnly").to_owned(), Tone::Dim));
    }
    if draft.repeat == RepeatMode::Week && draft.weekdays.is_empty() {
        return Some((env.t("repeat.weekdaysNeeded").to_owned(), Tone::Warn));
    }
    let rule = draft.repeat_rule()?;
    if !day::valid(&draft.date) {
        return None;
    }
    let next = next_by_rule(&draft.date, &rule, today);
    let text = match rule {
        RepeatRule::Week { .. } => env.tf("repeat.weeklyHint", &[("next", &next)]),
        RepeatRule::Month => {
            let day_num = day::parts(&draft.date).map_or(1, |(_, _, d)| d);
            let d_str = if is_zh(env) { day_num.to_string() } else { ordinal(day_num) };
            let key = if day_num > 28 { "repeat.monthEndHint" } else { "repeat.monthlyHint" };
            env.tf(key, &[("d", &d_str), ("next", &next)])
        }
    };
    Some((text, Tone::Dim))
}

fn lunar_month_options(year: i32, zh: bool) -> Vec<Opt> {
    let leap = lunar::leap_month(year);
    let mut opts = Vec::with_capacity(13);
    for month in 1..=12 {
        opts.push(Opt::new(month.to_string(), lunar::month_name(month, false, zh)));
        if month == leap {
            opts.push(Opt::new(format!("{month}L"), lunar::month_name(month, true, zh)));
        }
    }
    opts
}

fn lunar_day_options(year: i32, month: u32, leap: bool, zh: bool) -> Vec<Opt> {
    let max_days = lunar::month_days(year, month, leap).max(29);
    (1..=max_days).map(|d| Opt::new(d.to_string(), lunar::day_name(d, zh))).collect()
}

pub fn render(state: &Countdown, draft: &FormDraft, today: &str, env: &Env) -> Node {
    let zh = is_zh(env);
    let full = state.book.items.len() >= MAX_ITEMS;
    let locked = if full && draft.editing_id.is_none() {
        env.tf("form.full", &[("max", &MAX_ITEMS)])
    } else {
        String::new()
    };
    let mut rows = Vec::new();
    let mut title_field = Field::new(
        "title",
        env.t("form.title"),
        Control::Text { value: draft.title.clone(), placeholder: env.t("form.titlePlaceholder").to_owned() },
    );
    title_field.disabled = locked.clone();
    rows.push(title_field);

    let cal_opts = vec![
        Opt::new("solar", env.t("form.calendarSolar")),
        Opt::new("lunar", env.t("form.calendarLunar")),
    ];
    let mut cal_field = Field::new(
        "calendar",
        env.t("form.calendar"),
        Control::Choice {
            options: cal_opts,
            value: if draft.calendar == Calendar::Lunar { "lunar" } else { "solar" }.to_owned(),
        },
    );
    if !locked.is_empty() {
        cal_field.disabled = locked.clone();
    } else if matches!(draft.repeat, RepeatMode::Month | RepeatMode::Week) {
        cal_field.disabled = env.t("repeat.solarOnly").to_owned();
    }
    rows.push(cal_field);

    if draft.calendar == Calendar::Solar {
        let date_label = if draft.repeat == RepeatMode::Week { env.t("form.startDate") } else { env.t("form.date") };
        let mut date_field = Field::new("date", date_label, Control::Date { value: draft.date.clone() });
        date_field.disabled = locked.clone();
        rows.push(date_field);
    } else {
        let mut year_field = Field::new(
            "lunar_year",
            env.t("form.lunarYear"),
            Control::Number {
                value: f64::from(draft.lunar.year),
                min: f64::from(LUNAR_MIN_YEAR),
                max: f64::from(LUNAR_MAX_YEAR),
                step: 1.0,
            },
        );
        year_field.disabled = locked.clone();
        rows.push(year_field);

        let month_val = if draft.lunar.leap { format!("{}L", draft.lunar.month) } else { draft.lunar.month.to_string() };
        let mut month_field = Field::new(
            "lunar_month",
            env.t("form.lunarMonth"),
            Control::Select { options: lunar_month_options(draft.lunar.year, zh), value: month_val },
        );
        month_field.disabled = locked.clone();
        rows.push(month_field);

        let mut day_field = Field::new(
            "lunar_day",
            env.t("form.lunarDay"),
            Control::Select {
                options: lunar_day_options(draft.lunar.year, draft.lunar.month, draft.lunar.leap, zh),
                value: draft.lunar.day.to_string(),
            },
        );
        day_field.disabled = locked.clone();
        rows.push(day_field);

        if let Some(solar) = draft.solar_preview() {
            rows.push(Field::new("solar_preview", env.t("form.solarPreview"), Control::Status { text: solar, tone: Tone::Dim }));
        }
    }

    let kind_opts = vec![
        Opt::new("countdown", env.t("form.kindCountdown")),
        Opt::new("anniversary", env.t("form.kindAnniversary")),
    ];
    let mut kind_field = Field::new(
        "kind",
        env.t("form.kind"),
        Control::Choice {
            options: kind_opts,
            value: if draft.kind == Kind::Anniversary { "anniversary" } else { "countdown" }.to_owned(),
        },
    );
    kind_field.disabled = locked.clone();
    rows.push(kind_field);

    let mut repeat_opts = vec![
        Opt::new("none", env.t("repeat.none")),
        Opt::new("year", env.t("repeat.year")),
    ];
    if draft.calendar == Calendar::Solar {
        repeat_opts.push(Opt::new("month", env.t("repeat.month")));
        repeat_opts.push(Opt::new("week", env.t("repeat.week")));
    }
    let rep_val = match draft.repeat {
        RepeatMode::None => "none",
        RepeatMode::Year => "year",
        RepeatMode::Month => "month",
        RepeatMode::Week => "week",
    };
    let mut rep_field = Field::new(
        "repeat",
        env.t("form.repeat"),
        Control::Choice { options: repeat_opts, value: rep_val.to_owned() },
    );
    rep_field.disabled = locked.clone();
    rows.push(rep_field);

    if draft.calendar == Calendar::Solar && draft.repeat == RepeatMode::Week {
        let values: Vec<u8> = draft.weekdays.iter().map(|&d| day::sun0_to_mon1(d)).collect();
        let mut wk_field = Field::new("weekdays", env.t("form.weekdays"), Control::Weekdays { values });
        wk_field.disabled = locked.clone();
        rows.push(wk_field);
    }

    if let Some(editing_id) = &draft.editing_id {
        let current_bg = state.book.items.iter().find(|i| &i.id == editing_id).and_then(|i| i.bg_path.clone());
        rows.push(Field::new(
            "bg_path",
            env.t("form.background"),
            Control::Path { value: current_bg.clone().unwrap_or_default(), folder: false },
        ));
        if current_bg.is_some() {
            rows.push(Field::new(
                "bg_clear",
                env.t("form.bgCurrent"),
                Control::Button { label: env.t("form.clearBg").to_owned() },
            ));
        }
    }

    let heading = if draft.editing_id.is_some() { env.t("form.editTitle") } else { env.t("form.addTitle") };
    let section = Section { title: heading.to_owned(), hint: locked.clone(), rows };
    let made = form([section]).on(Act::FormField);

    let submit_label = if draft.editing_id.is_some() { env.t("form.save") } else { env.t("form.add") };
    let ready = draft.can_submit(full) && !state.screen.submitting;
    let mut actions: Vec<Node> = Vec::new();
    if draft.editing_id.is_some() || state.screen.in_island_form {
        actions.push(button(env.t("form.cancel")).ghost().on(Act::FormCancel).into());
    }
    actions.push(button(submit_label).primary().disabled(!ready).busy(state.screen.submitting).on(Act::FormSubmit).into());

    let mut parts: Vec<Node> = vec![made.into()];
    if let Some((hint, tone)) = repeat_hint(draft, today, env) {
        parts.push(text(hint).tone(tone).size(Size::S).lines(3).into());
    }
    if let Some(err) = &draft.error {
        parts.push(text(err.as_str()).tone(Tone::Danger).size(Size::S).lines(3).into());
    }
    parts.push(row(actions).gap(Size::S).wrap().into());
    column(parts).gap(Size::S).into()
}

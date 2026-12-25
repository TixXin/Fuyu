use std::collections::BTreeSet;

use fuyu_plugin::Env;
use serde::{Deserialize, Serialize};

use crate::day;
use crate::lunar::{self, LunarDate};

pub const MAX_ITEMS: usize = 200;
pub const MAX_TITLE: usize = 80;
pub const MAX_BG_FILE: u64 = 512_000;
pub const MAX_BG_DATA_URL: usize = 700_000;
pub const WEEK_ORDER: [u8; 7] = [1, 2, 3, 4, 5, 6, 0];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Countdown,
    Anniversary,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Calendar {
    #[default]
    Solar,
    Lunar,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "every", rename_all = "lowercase")]
pub enum RepeatRule {
    Month,
    Week { weekdays: Vec<u8> },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    #[default]
    None,
    Year,
    Month,
    Week,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortOrder {
    #[default]
    Date,
    Manual,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PastMode {
    #[default]
    Elapsed,
    Hide,
    Dim,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarTarget {
    #[default]
    Pinned,
    Nearest,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarStyle {
    #[default]
    Days,
    Icon,
    Title,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub order: SortOrder,
    pub page_rows: usize,
    pub show_date: bool,
    pub past_mode: PastMode,
    pub remind_on_day: bool,
    pub remind_ahead: bool,
    pub ahead_days: i32,
    pub remind_hour: u32,
    pub remind_minute: u32,
    pub show_in_bar: bool,
    pub bar_target: BarTarget,
    pub bar_style: BarStyle,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            order: SortOrder::Date,
            page_rows: 5,
            show_date: false,
            past_mode: PastMode::Elapsed,
            remind_on_day: true,
            remind_ahead: false,
            ahead_days: 1,
            remind_hour: 9,
            remind_minute: 0,
            show_in_bar: true,
            bar_target: BarTarget::Pinned,
            bar_style: BarStyle::Days,
        }
    }
}

impl Settings {
    pub fn read(env: &Env) -> Self {
        let order = match env.setting::<String>("order").as_str() {
            "manual" => SortOrder::Manual,
            _ => SortOrder::Date,
        };
        let page_rows = match env.setting::<u32>("pageRows") {
            0 => 0,
            3 => 3,
            10 => 10,
            _ => 5,
        };
        let past_mode = match env.setting::<String>("pastMode").as_str() {
            "hide" => PastMode::Hide,
            "dim" => PastMode::Dim,
            _ => PastMode::Elapsed,
        };
        let ahead_days = match env.setting::<u32>("aheadDays") {
            3 => 3,
            7 => 7,
            _ => 1,
        };
        let (remind_hour, remind_minute) = day::clock(&env.setting::<String>("remindTime")).unwrap_or((9, 0));
        let bar_target = match env.setting::<String>("barTarget").as_str() {
            "nearest" => BarTarget::Nearest,
            _ => BarTarget::Pinned,
        };
        let bar_style = match env.setting::<String>("barStyle").as_str() {
            "icon" => BarStyle::Icon,
            "title" => BarStyle::Title,
            _ => BarStyle::Days,
        };
        Self {
            order,
            page_rows,
            show_date: env.setting("showDate"),
            past_mode,
            remind_on_day: env.setting("remindOnDay"),
            remind_ahead: env.setting("remindAhead"),
            ahead_days,
            remind_hour,
            remind_minute,
            show_in_bar: env.setting("showInBar"),
            bar_target,
            bar_style,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CountdownItem {
    pub id: String,
    pub title: String,
    pub date: String,
    #[serde(default)]
    pub calendar: Calendar,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lunar: Option<LunarDate>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub repeat: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_rule: Option<RepeatRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg_rev: Option<u64>,
}

impl CountdownItem {
    pub fn repeat_mode(&self) -> RepeatMode {
        match &self.repeat_rule {
            Some(RepeatRule::Month) => RepeatMode::Month,
            Some(RepeatRule::Week { .. }) => RepeatMode::Week,
            None if self.repeat => RepeatMode::Year,
            None => RepeatMode::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    Left(i32),
    Today,
    Past(i32),
    Day(i32),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reminded {
    pub day: String,
    pub ids: Vec<String>,
}

impl Reminded {
    pub fn has(&self, today: &str, id: &str) -> bool {
        self.day == today && self.ids.iter().any(|known| known == id)
    }

    pub fn mark(&mut self, today: &str, id: &str) {
        if self.day != today {
            self.day = today.to_owned();
            self.ids.clear();
        }
        if !self.ids.iter().any(|known| known == id) {
            self.ids.push(id.to_owned());
        }
    }

    pub fn merge_from(&mut self, other: &Reminded, today: &str) {
        if other.day == today {
            for id in &other.ids {
                self.mark(today, id);
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Book {
    pub items: Vec<CountdownItem>,
    pub reminded: Reminded,
    pub sample: bool,
    pub seeded: bool,
    pub imported: bool,
    pub serial: u64,
}

#[derive(Clone, Debug)]
pub struct DraftInput {
    pub title: String,
    pub date: String,
    pub calendar: Calendar,
    pub lunar: Option<LunarDate>,
    pub kind: Kind,
    pub repeat: bool,
    pub repeat_rule: Option<RepeatRule>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DraftError {
    EmptyTitle,
    InvalidDate,
    InvalidRepeat,
    Full,
}

pub struct PageSlice<'a> {
    pub hero: Option<&'a CountdownItem>,
    pub rows: Vec<&'a CountdownItem>,
    pub hidden: usize,
}

pub fn clean_title(raw: &str) -> String {
    raw.trim().chars().take(MAX_TITLE).collect()
}

pub fn clean_weekdays(raw: &[u8]) -> Vec<u8> {
    WEEK_ORDER.into_iter().filter(|day| raw.contains(day)).collect()
}

pub fn clean_repeat_rule(rule: Option<RepeatRule>) -> Option<RepeatRule> {
    match rule? {
        RepeatRule::Month => Some(RepeatRule::Month),
        RepeatRule::Week { weekdays } => {
            let cleaned = clean_weekdays(&weekdays);
            (!cleaned.is_empty()).then_some(RepeatRule::Week { weekdays: cleaned })
        }
    }
}

pub fn resolve_date(calendar: Calendar, date: &str, lunar_raw: Option<LunarDate>) -> Option<(String, Calendar, Option<LunarDate>)> {
    if calendar == Calendar::Lunar {
        let resolved_lunar = lunar_raw
            .and_then(lunar::normalize)
            .or_else(|| day::valid(date.trim()).then(|| lunar::solar_to_lunar(date.trim())).flatten())?;
        let solar = lunar::lunar_to_solar(resolved_lunar.year, resolved_lunar.month, resolved_lunar.day, resolved_lunar.leap, true)?;
        return Some((solar, Calendar::Lunar, Some(resolved_lunar)));
    }
    let trimmed = date.trim();
    day::valid(trimmed).then(|| (trimmed.to_owned(), Calendar::Solar, None))
}

pub fn with_repeat(mut item: CountdownItem, repeat: bool, rule: Option<RepeatRule>) -> CountdownItem {
    item.repeat = repeat;
    item.repeat_rule = None;
    if item.calendar == Calendar::Lunar {
        return item;
    }
    let Some(rule) = clean_repeat_rule(rule) else {
        return item;
    };
    if let RepeatRule::Week { weekdays } = &rule
        && item.kind == Kind::Countdown
    {
        item.date = day::next_weekday(&item.date, weekdays);
    }
    item.repeat = false;
    item.repeat_rule = Some(rule);
    item
}

pub fn resolve_lunar_ref(item: &CountdownItem) -> Option<LunarDate> {
    if item.calendar != Calendar::Lunar {
        return None;
    }
    item.lunar.or_else(|| lunar::solar_to_lunar(&item.date))
}

pub fn next_by_rule(date: &str, rule: &RepeatRule, today: &str) -> String {
    match rule {
        RepeatRule::Week { weekdays } => {
            let start = if date > today { date } else { today };
            day::next_weekday(start, weekdays)
        }
        RepeatRule::Month => {
            if date >= today {
                return date.to_owned();
            }
            let Some((year, month, _)) = day::parts(today) else {
                return date.to_owned();
            };
            let this_month = day::month_day_in(date, year, month);
            if this_month.as_str() >= today {
                this_month
            } else if month == 12 {
                day::month_day_in(date, year + 1, 1)
            } else {
                day::month_day_in(date, year, month + 1)
            }
        }
    }
}

pub fn effective_date(item: &CountdownItem, today: &str) -> String {
    if let Some(rule) = &item.repeat_rule {
        return next_by_rule(&item.date, rule, today);
    }
    if !item.repeat || day::between(today, &item.date) >= 0 {
        return item.date.clone();
    }
    if item.calendar == Calendar::Lunar
        && let Some(lunar_ref) = resolve_lunar_ref(item)
    {
        let base_year = lunar::solar_to_lunar(today)
            .map(|d| d.year)
            .or_else(|| day::parts(today).map(|(y, _, _)| y))
            .unwrap_or(2026);
        for year in (base_year - 1)..=(base_year + 2) {
            if let Some(candidate) = lunar::lunar_to_solar(year, lunar_ref.month, lunar_ref.day, lunar_ref.leap, false)
                && day::between(today, &candidate) >= 0
            {
                return candidate;
            }
        }
    }
    let year = day::parts(today).map_or(2026, |(y, _, _)| y);
    let this_year = day::occurrence_in(&item.date, year);
    if day::between(today, &this_year) >= 0 {
        this_year
    } else {
        day::occurrence_in(&item.date, year + 1)
    }
}

pub fn read_item(item: &CountdownItem, today: &str) -> Reading {
    let since = day::between(today, &item.date);
    if item.kind == Kind::Anniversary && since <= 0 {
        return Reading::Day(1 - since);
    }
    let delta = if item.kind == Kind::Anniversary { since } else { day::between(today, &effective_date(item, today)) };
    match delta.cmp(&0) {
        std::cmp::Ordering::Equal => Reading::Today,
        std::cmp::Ordering::Greater => Reading::Left(delta),
        std::cmp::Ordering::Less => Reading::Past(-delta),
    }
}

pub fn years_since(item: &CountdownItem, target_day: &str) -> i32 {
    let next = effective_date(item, target_day);
    if item.calendar == Calendar::Lunar
        && let (Some(base), Some(hit)) = (resolve_lunar_ref(item), lunar::solar_to_lunar(&next))
    {
        return hit.year - base.year;
    }
    let start_year = day::parts(&item.date).map_or(0, |(y, _, _)| y);
    let next_year = day::parts(&next).map_or(start_year, |(y, _, _)| y);
    next_year - start_year
}

fn rank(item: &CountdownItem, today: &str) -> (u8, i32) {
    match read_item(item, today) {
        Reading::Today => (0, 0),
        Reading::Left(days) => (0, days),
        Reading::Day(n) => {
            if item.repeat || item.repeat_rule.is_some() {
                (0, day::between(today, &effective_date(item, today)))
            } else {
                (1, n)
            }
        }
        Reading::Past(days) => (2, days),
    }
}

pub fn sort_by_date<'a>(items: &[&'a CountdownItem], today: &str) -> Vec<&'a CountdownItem> {
    let mut ordered = items.to_vec();
    ordered.sort_by_key(|item| rank(item, today));
    ordered
}

pub fn visible_items<'a>(items: &'a [CountdownItem], settings: &Settings, today: &str) -> Vec<&'a CountdownItem> {
    items
        .iter()
        .filter(|item| settings.past_mode != PastMode::Hide || !matches!(read_item(item, today), Reading::Past(_)))
        .collect()
}

pub fn page_view<'a>(items: &'a [CountdownItem], settings: &Settings, today: &str) -> PageSlice<'a> {
    let visible = visible_items(items, settings, today);
    let ordered = match settings.order {
        SortOrder::Manual => visible,
        SortOrder::Date => sort_by_date(&visible, today),
    };
    let hero = ordered.iter().copied().find(|item| item.pinned).or_else(|| ordered.first().copied());
    let rest: Vec<&CountdownItem> = ordered.into_iter().filter(|item| hero.is_none_or(|h| h.id != item.id)).collect();
    let shown = rest.len().min(settings.page_rows);
    let hidden = rest.len().saturating_sub(shown);
    PageSlice { hero, rows: rest.into_iter().take(shown).collect(), hidden }
}

pub fn bar_item<'a>(items: &'a [CountdownItem], settings: &Settings, today: &str) -> Option<&'a CountdownItem> {
    let visible = visible_items(items, settings, today);
    let sorted = sort_by_date(&visible, today);
    match settings.bar_target {
        BarTarget::Pinned => sorted.iter().copied().find(|item| item.pinned).or_else(|| sorted.first().copied()),
        BarTarget::Nearest => sorted.first().copied(),
    }
}

pub fn sample_items(zh: bool, today: &str, titles: [String; 3]) -> Vec<CountdownItem> {
    let [first, second, third] = titles;
    let year = day::parts(today).map_or(2027, |(y, _, _)| y);
    if zh {
        let mut list = vec![CountdownItem {
            id: "sample-new-year".into(),
            title: first,
            date: format!("{year:04}-01-01"),
            calendar: Calendar::Solar,
            lunar: None,
            pinned: true,
            kind: Kind::Countdown,
            repeat: true,
            repeat_rule: None,
            bg_path: None,
            bg_rev: None,
        }];
        if let Some(solar) = lunar::lunar_to_solar(year, 1, 1, false, true) {
            list.push(CountdownItem {
                id: "sample-spring-festival".into(),
                title: second,
                date: solar,
                calendar: Calendar::Lunar,
                lunar: Some(LunarDate { year, month: 1, day: 1, leap: false }),
                pinned: false,
                kind: Kind::Countdown,
                repeat: true,
                repeat_rule: None,
                bg_path: None,
                bg_rev: None,
            });
        }
        list.push(CountdownItem {
            id: "sample-this-year".into(),
            title: third,
            date: format!("{year:04}-01-01"),
            calendar: Calendar::Solar,
            lunar: None,
            pinned: false,
            kind: Kind::Anniversary,
            repeat: false,
            repeat_rule: None,
            bg_path: None,
            bg_rev: None,
        });
        return list;
    }
    vec![
        CountdownItem {
            id: "sample-new-year".into(),
            title: first,
            date: format!("{year:04}-01-01"),
            calendar: Calendar::Solar,
            lunar: None,
            pinned: true,
            kind: Kind::Countdown,
            repeat: true,
            repeat_rule: None,
            bg_path: None,
            bg_rev: None,
        },
        CountdownItem {
            id: "sample-mid-year".into(),
            title: second,
            date: format!("{year:04}-07-01"),
            calendar: Calendar::Solar,
            lunar: None,
            pinned: false,
            kind: Kind::Countdown,
            repeat: true,
            repeat_rule: None,
            bg_path: None,
            bg_rev: None,
        },
        CountdownItem {
            id: "sample-this-year".into(),
            title: third,
            date: format!("{year:04}-01-01"),
            calendar: Calendar::Solar,
            lunar: None,
            pinned: false,
            kind: Kind::Anniversary,
            repeat: false,
            repeat_rule: None,
            bg_path: None,
            bg_rev: None,
        },
    ]
}

pub fn normalize_item(mut item: CountdownItem) -> Option<CountdownItem> {
    let title = clean_title(&item.title);
    if item.id.trim().is_empty() || title.is_empty() {
        return None;
    }
    let (date, calendar, lunar_date) = resolve_date(item.calendar, &item.date, item.lunar)?;
    item.title = title;
    item.date = date;
    item.calendar = calendar;
    item.lunar = lunar_date;
    let repeat = item.repeat;
    let rule = item.repeat_rule.take();
    Some(with_repeat(item, repeat, rule))
}

pub fn enforce_invariants(items: &mut Vec<CountdownItem>) {
    let mut seen = BTreeSet::new();
    let mut kept = Vec::with_capacity(items.len());
    for item in items.drain(..) {
        if let Some(clean) = normalize_item(item)
            && seen.insert(clean.id.clone())
        {
            kept.push(clean);
            if kept.len() >= MAX_ITEMS {
                break;
            }
        }
    }
    let mut pinned = false;
    for item in &mut kept {
        if item.pinned && pinned {
            item.pinned = false;
        }
        if item.pinned {
            pinned = true;
        }
    }
    *items = kept;
}

impl Book {
    pub fn next_id(&mut self) -> String {
        self.serial = self.serial.saturating_add(1);
        format!("cd-{}", self.serial)
    }

    pub fn add(&mut self, draft: DraftInput) -> Result<String, DraftError> {
        let title = clean_title(&draft.title);
        if title.is_empty() {
            return Err(DraftError::EmptyTitle);
        }
        if let Some(RepeatRule::Week { weekdays }) = &draft.repeat_rule
            && clean_weekdays(weekdays).is_empty()
        {
            return Err(DraftError::InvalidRepeat);
        }
        let (date, calendar, lunar_date) = resolve_date(draft.calendar, &draft.date, draft.lunar).ok_or(DraftError::InvalidDate)?;
        if self.items.len() >= MAX_ITEMS {
            return Err(DraftError::Full);
        }
        let id = self.next_id();
        let item = with_repeat(
            CountdownItem {
                id: id.clone(),
                title,
                date,
                calendar,
                lunar: lunar_date,
                pinned: self.items.is_empty(),
                kind: draft.kind,
                repeat: false,
                repeat_rule: None,
                bg_path: None,
                bg_rev: None,
            },
            draft.repeat,
            draft.repeat_rule,
        );
        self.items.push(item);
        self.sample = false;
        self.seeded = true;
        Ok(id)
    }

    pub fn update(&mut self, id: &str, draft: DraftInput) -> Result<bool, DraftError> {
        let title = clean_title(&draft.title);
        if title.is_empty() {
            return Err(DraftError::EmptyTitle);
        }
        if let Some(RepeatRule::Week { weekdays }) = &draft.repeat_rule
            && clean_weekdays(weekdays).is_empty()
        {
            return Err(DraftError::InvalidRepeat);
        }
        let (date, calendar, lunar_date) = resolve_date(draft.calendar, &draft.date, draft.lunar).ok_or(DraftError::InvalidDate)?;
        let Some(existing) = self.items.iter_mut().find(|item| item.id == id) else {
            return Ok(false);
        };
        let mut updated = existing.clone();
        updated.title = title;
        updated.date = date;
        updated.calendar = calendar;
        updated.lunar = lunar_date;
        updated.kind = draft.kind;
        *existing = with_repeat(updated, draft.repeat, draft.repeat_rule);
        self.sample = false;
        self.seeded = true;
        Ok(true)
    }

    pub fn remove(&mut self, id: &str) -> Option<(usize, CountdownItem)> {
        let at = self.items.iter().position(|item| item.id == id)?;
        let removed = self.items.remove(at);
        self.sample = false;
        self.seeded = true;
        Some((at, removed))
    }

    pub fn restore(&mut self, at: usize, item: CountdownItem) {
        if self.items.len() >= MAX_ITEMS || self.items.iter().any(|known| known.id == item.id) {
            return;
        }
        let mut item = item;
        if item.pinned && self.items.iter().any(|known| known.pinned) {
            item.pinned = false;
        }
        let target = at.min(self.items.len());
        self.items.insert(target, item);
        self.sample = false;
        self.seeded = true;
    }

    pub fn toggle_pin(&mut self, id: &str) -> bool {
        if !self.items.iter().any(|item| item.id == id) {
            return false;
        }
        for item in &mut self.items {
            item.pinned = if item.id == id { !item.pinned } else { false };
        }
        self.sample = false;
        self.seeded = true;
        true
    }

    pub fn move_before(&mut self, id: &str, before: Option<&str>) -> bool {
        let Some(from) = self.items.iter().position(|item| item.id == id) else {
            return false;
        };
        let item = self.items.remove(from);
        let target = match before.and_then(|wanted| self.items.iter().position(|other| other.id == wanted)) {
            Some(pos) => pos,
            None => self.items.len(),
        };
        self.items.insert(target, item);
        self.sample = false;
        self.seeded = true;
        true
    }

    pub fn shift(&mut self, id: &str, delta: isize) -> bool {
        let Some(from) = self.items.iter().position(|item| item.id == id) else {
            return false;
        };
        let target = from.saturating_add_signed(delta).min(self.items.len().saturating_sub(1));
        if target == from {
            return false;
        }
        let item = self.items.remove(from);
        self.items.insert(target, item);
        self.sample = false;
        self.seeded = true;
        true
    }

    pub fn restore_sample(&mut self, zh: bool, today: &str, titles: [String; 3]) -> bool {
        if !self.items.is_empty() && !self.sample {
            return false;
        }
        self.items = sample_items(zh, today, titles);
        self.sample = true;
        self.seeded = true;
        true
    }
}

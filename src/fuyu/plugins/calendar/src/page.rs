use fuyu_plugin::view::{
    Clock, DayMark, DayNote, IconSource, Node, Tab, Tone, WeekStart, button, calendar as month, column, day_note, empty, input, moment,
    row, tabs, text, time_text, timeline,
};
use fuyu_plugin::Env;

use crate::agenda::{self, Mark, Shown, Special};
use crate::alerts;
use crate::civil::{DAY_MS, MINUTE_MS, civil_from_days, clock, date_string, day_of, weekday};
use crate::model::{HOLIDAY_HOST, read_window};
use crate::{Act, Calendar, manage, sync};

pub const TODO_INPUT: &str = "todo";
const RANGE_VIEW: &str = "range";
const AGENDA_ROWS: usize = 48;
const SUNDAY_REGIONS: [&str; 15] = ["us", "ca", "jp", "kr", "tw", "hk", "mo", "il", "br", "mx", "ph", "in", "za", "sa", "au"];

pub fn week_start(written: &str, locale: &str) -> WeekStart {
    match written {
        "sunday" => return WeekStart::Sunday,
        "monday" => return WeekStart::Monday,
        _ => {}
    }
    let region = locale.rsplit(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
    if locale.contains(['-', '_']) && SUNDAY_REGIONS.contains(&region.as_str()) {
        WeekStart::Sunday
    } else {
        WeekStart::Monday
    }
}

pub(crate) struct Page<'a> {
    pub(crate) calendar: &'a Calendar,
    pub(crate) env: &'a Env,
    pub(crate) now: i64,
    pub(crate) today: i64,
    pub(crate) selected: i64,
    pub(crate) shown: Vec<Shown>,
    pub(crate) marks: std::collections::BTreeMap<i64, Special>,
    pub(crate) shift: i64,
}

impl Page<'_> {
    pub(crate) fn t(&self, key: &str) -> String {
        self.env.t(key).to_owned()
    }

    fn local_day(&self, at: i64) -> i64 {
        day_of(at + self.shift)
    }

    pub(crate) fn on_day(&self, day: i64) -> Vec<&Shown> {
        self.shown
            .iter()
            .filter(|shown| {
                let first = self.local_day(shown.event.start_ms);
                let last = self.local_day(shown.event.end_ms.max(shown.event.start_ms + 1) - 1);
                (first..=last).contains(&day)
                    && !(shown.event.all_day && agenda::holiday_title(&shown.event.title).is_some())
            })
            .collect()
    }

    pub(crate) fn title_of(&self, shown: &Shown) -> String {
        if shown.event.title.is_empty() { self.t("event.untitled") } else { shown.event.title.clone() }
    }

    pub(crate) fn day_name(&self, day: i64) -> String {
        let (_, month, date) = civil_from_days(day);
        let week = self.t(&format!("week.{}", weekday(day)));
        let plain = self.env.tf("day.name", &[("month", &month), ("day", &date), ("week", &week)]);
        if day == self.today {
            self.env.tf("day.today", &[("date", &plain)])
        } else if day == self.today + 1 {
            self.env.tf("day.tomorrow", &[("date", &plain)])
        } else {
            plain
        }
    }

    fn subtitle(&self, day: i64) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(special) = self.marks.get(&day) {
            if !special.name.is_empty() {
                parts.push(special.name.clone());
            }
            if special.mark == Mark::Work {
                parts.push(self.t("day.makeup"));
            }
        }
        if self.calendar.prefs().world_days
            && let Some(name) = agenda::world_day(day, !self.env.locale().starts_with("zh"))
        {
            parts.push(name.to_owned());
        }
        if day == self.today
            && let Some((name, until, length)) = alerts::next_break(&self.marks, day)
        {
            let name = if name.is_empty() { self.t("day.break") } else { name };
            parts.push(self.env.tf("day.until", &[("name", &name), ("n", &until), ("length", &length)]));
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    pub(crate) fn when(&self, shown: &Shown) -> String {
        if shown.event.all_day {
            self.t(if shown.todo { "event.todo" } else { "event.all_day" })
        } else {
            clock(shown.event.start_ms + self.shift)
        }
    }

    fn event_row(&self, shown: &Shown, key: usize) -> Node {
        let event = &shown.event;
        let past = event.end_ms <= self.now && !event.all_day;
        let mut meta: Vec<String> = Vec::new();
        if let Some(location) = event.location.as_ref().filter(|location| Some(*location) != event.meeting_link.as_ref()) {
            meta.push(location.clone());
        }
        if !shown.calendars.is_empty() {
            meta.push(shown.calendars.join(" / "));
        }
        let mut lines: Vec<Node> = vec![text(self.title_of(shown)).lines(2).into()];
        if !meta.is_empty() {
            lines.push(text(meta.join(" · ")).dim().lines(2).into());
        }
        if past {
            lines.push(text(self.t("event.past")).dim().into());
        }
        let going = !event.all_day && event.start_ms <= self.now && self.now < event.end_ms;
        let tone = if going { Tone::Accent } else if past { Tone::Dim } else { Tone::Plain };
        let time = text(self.when(shown)).bold().tone(tone);
        let mut parts: Vec<Node> = vec![time.into(), column(lines).grow().into()];
        if let Some(link) = event.meeting_link.as_ref().filter(|_| !past) {
            let mut join = button(self.t("meeting.join_short")).on(Act::Join(link.clone()));
            join.name = self.env.tf("meeting.join_named", &[("title", &self.title_of(shown))]);
            parts.push(join.into());
        }
        row(parts).key(format!("{}:{}:{key}", event.uid, event.start_ms)).into()
    }

    pub(crate) fn empty_day(&self, day: i64) -> String {
        let window = read_window(self.now, self.calendar.offset(), "");
        let read = (window.from..window.to).contains(&(day * DAY_MS - self.shift + DAY_MS / 2));
        if self.calendar.reading() {
            self.t("day.reading")
        } else if read && self.calendar.held.values().any(|held| held.synced_ms.is_some()) {
            self.t("day.nothing")
        } else {
            self.t("day.unread")
        }
    }

    fn day_block(&self, day: i64, room: usize) -> Node {
        let events = self.on_day(day);
        let mut nodes: Vec<Node> = vec![text(self.day_name(day)).bold().into()];
        nodes.extend(self.subtitle(day).map(|line| Node::from(text(line).dim().lines(2))));
        if events.is_empty() && self.calendar.source_count() > 0 {
            nodes.push(text(self.empty_day(day)).dim().into());
        }
        let more = events.len().saturating_sub(room);
        let fold = self.calendar.prefs().fold_all_day && events.iter().filter(|shown| shown.event.all_day).count() > 1;
        let mut rest: Vec<Node> = Vec::new();
        let mut first = true;
        for (at, shown) in events.into_iter().take(room).enumerate() {
            let node = self.event_row(shown, at);
            if fold && shown.event.all_day && !std::mem::take(&mut first) {
                rest.push(node);
            } else {
                nodes.push(node);
            }
        }
        if !rest.is_empty() {
            let title = self.env.tf("day.more_all_day", &[("n", &rest.len())]);
            nodes.push(column(rest).title(title).foldable(format!("all-day-{day}"), false).into());
        }
        if more > 0 {
            nodes.push(text(self.env.tf("day.more", &[("n", &more)])).dim().into());
        }
        column(nodes).card().key(date_string(day)).into()
    }

    fn todo_box(&self) -> Node {
        let day = self.selected.max(self.today);
        let (_, month, date) = civil_from_days(day);
        let name = self.env.tf("todo.add", &[("month", &month), ("day", &date)]);
        let mut field = input(TODO_INPUT, name.clone()).placeholder(name).submit(Act::NewTodo);
        field.max_chars = 500;
        field.into()
    }

    fn status(&self) -> Node {
        let held = &self.calendar.held;
        let problems = held.values().filter(|held| held.problem.is_some()).count();
        let latest = held.values().filter_map(|held| held.synced_ms).max();
        let line = if self.calendar.reading() {
            text(self.t("status.syncing")).dim()
        } else if problems > 0 {
            text(self.env.tf("status.problems", &[("n", &problems)])).tone(Tone::Warn)
        } else if let Some(at) = latest {
            text(self.env.tf("status.updated", &[("at", &clock(at + self.shift))])).dim()
        } else {
            text(self.t("status.waiting")).dim()
        };
        let mut refresh = button(self.t("status.refresh")).ghost().on(Act::Refresh);
        refresh.icon = Some(IconSource::Name("refresh-cw".to_owned()));
        refresh.busy = self.calendar.reading();
        let mut settings = button(self.t("status.manage")).ghost().on(Act::Manage(true));
        settings.icon = Some(IconSource::Name("settings".to_owned()));
        let ranges = crate::RANGES.map(|id| Tab::new().with_id(id.to_owned()).with_label(self.t(&format!("range.{id}"))));
        let mut switch = tabs(self.range(), ranges).on(Act::Range);
        switch.name = self.t("range.name");
        row([Node::from(line.grow()), switch.into(), refresh.into(), settings.into()]).wrap().into()
    }

    fn range(&self) -> &str {
        let written = self.calendar.range.as_str();
        if crate::RANGES.contains(&written) { written } else { crate::RANGES[0] }
    }

    fn next_up(&self) -> Option<Node> {
        let prefs = self.calendar.prefs();
        let next = alerts::upcoming(&self.shown, prefs, &self.calendar.quiet, self.now)?;
        let event = &next.event;
        let title = self.title_of(next);
        let mut parts: Vec<Node> = vec![text(title.clone()).bold().grow().lines(2).into()];
        if event.start_ms > self.now {
            parts.push(time_text(Clock::Countdown(event.start_ms as u64)).into());
        } else if prefs.hold_minutes == -1 {
            parts.push(text(self.t("meeting.left")).dim().into());
            parts.push(time_text(Clock::Countdown(event.end_ms as u64)).into());
        } else {
            parts.push(text(self.t("meeting.started")).tone(Tone::Accent).into());
        }
        if let Some(link) = &event.meeting_link {
            let mut join = button(self.t("meeting.join")).primary().on(Act::Join(link.clone()));
            join.name = self.env.tf("meeting.join_named", &[("title", &title)]);
            parts.push(join.into());
        }
        Some(row(parts).card().key("next").into())
    }

    fn problems(&self) -> Option<Node> {
        let t = |key: &str| self.t(key);
        let mut lines: Vec<Node> = Vec::new();
        for source in &self.calendar.sources {
            if let Some(problem) = self.calendar.held.get(&source.id).and_then(|held| held.problem.as_ref()) {
                let line = self.env.tf("status.of", &[("name", &source.name), ("why", &sync::message(problem, &t))]);
                lines.push(column([Node::from(text(line).tone(Tone::Warn).lines(3))]).key(source.id.clone()).into());
            }
        }
        for (key, held) in self.calendar.held.iter().filter(|(_, held)| !held.owner.is_empty()) {
            if let Some(problem) = &held.problem {
                let line = self.env.tf("status.of", &[("name", &held.name), ("why", &sync::message(problem, &t))]);
                lines.push(column([Node::from(text(line).tone(Tone::Warn).lines(3))]).key(key.clone()).into());
            }
        }
        if lines.is_empty() {
            return None;
        }
        lines.push(row([button(self.t("status.retry")).on(Act::Refresh)]).into());
        Some(column(lines).card().key("problems").into())
    }

    fn notes(&self) -> Vec<DayNote> {
        let mut days = std::collections::BTreeMap::<i64, DayNote>::new();
        let note = |day: i64| day_note(date_string(day), "");
        for (day, special) in &self.marks {
            let entry = days.entry(*day).or_insert_with(|| note(*day));
            entry.mark = Some(if special.mark == Mark::Off { DayMark::Rest } else { DayMark::Work });
            entry.text = special.name.clone();
            entry.hint = special.name.clone();
        }
        for shown in &self.shown {
            if shown.event.all_day && agenda::holiday_title(&shown.event.title).is_some() {
                continue;
            }
            let first = self.local_day(shown.event.start_ms);
            let last = self.local_day(shown.event.end_ms.max(shown.event.start_ms + 1) - 1);
            for day in first..=last.min(first + 62) {
                let entry = days.entry(day).or_insert_with(|| note(day));
                if entry.dots.is_empty() {
                    entry.dots.push(Tone::Accent);
                }
            }
        }
        if self.calendar.prefs().world_days {
            let english = !self.env.locale().starts_with("zh");
            let around = self.selected;
            for day in around - 45..=around + 45 {
                if let Some(name) = agenda::world_day(day, english) {
                    let entry = days.entry(day).or_insert_with(|| note(day));
                    if entry.text.is_empty() {
                        entry.text = name.to_owned();
                        entry.hint = name.to_owned();
                    }
                }
            }
        }
        let around = self.selected;
        days.into_iter().filter(|(day, _)| (day - around).abs() <= 400).map(|(_, note)| note).take(200).collect()
    }

    fn grid(&self) -> Node {
        let prefs = self.calendar.prefs();
        let mut grid = month(self.t("month.name"))
            .selected(date_string(self.selected))
            .today(date_string(self.today))
            .notes(self.notes())
            .week_start(week_start(&prefs.week_start, self.env.locale()))
            .on_pick(Act::Pick)
            .on_turn(Act::Turn);
        if prefs.week_numbers {
            grid = grid.weeks();
        }
        if !self.calendar.ui.month.is_empty() {
            grid = grid.month(self.calendar.ui.month.clone());
        }
        let mut nodes: Vec<Node> = vec![grid.into()];
        if self.selected != self.today || !self.calendar.ui.month.is_empty() {
            nodes.push(row([button(self.t("month.today")).ghost().on(Act::Today)]).into());
        }
        column(nodes).into()
    }

    fn days(&self) -> Vec<i64> {
        match self.range() {
            "sevenDays" => (self.selected..self.selected + 7).collect(),
            "week" => {
                let first = week_start(&self.calendar.prefs().week_start, self.env.locale());
                let offset = match first {
                    WeekStart::Sunday => (weekday(self.selected) + 1) % 7,
                    _ => weekday(self.selected),
                };
                let start = self.selected - i64::from(offset);
                (start..start + 7).collect()
            }
            _ if self.selected == self.today => vec![self.today, self.today + 1],
            _ => vec![self.selected],
        }
    }

    fn agenda(&self) -> Node {
        if self.range() == "week" {
            return self.week();
        }
        let days = self.days();
        let room = AGENDA_ROWS / days.len().max(1);
        column(days.into_iter().map(|day| self.day_block(day, room))).key(RANGE_VIEW).into()
    }

    fn week(&self) -> Node {
        let mut moments = Vec::new();
        for day in self.days() {
            let midnight = day * DAY_MS - self.shift;
            for (at, shown) in self.on_day(day).into_iter().enumerate().take(12) {
                let start = shown.event.start_ms.max(midnight);
                let id = format!("{day}:{at}");
                let mut one = moment(id, start.max(0) as u64, self.title_of(shown));
                if shown.event.all_day {
                    one = one.all_day();
                } else {
                    one = one.until(shown.event.end_ms.max(0) as u64);
                }
                if let Some(link) = &shown.event.meeting_link {
                    let mut join = button(self.t("meeting.join_short")).on(Act::Join(link.clone()));
                    join.name = self.env.tf("meeting.join_named", &[("title", &self.title_of(shown))]);
                    one = one.button(join);
                }
                if !shown.calendars.is_empty() {
                    one = one.meta(text(shown.calendars.join(" / ")).dim());
                }
                moments.push(one);
            }
        }
        moments.truncate(60);
        timeline("week", moments).name(self.t("range.week")).empty(text(self.empty_day(self.selected)).dim()).into()
    }
}

fn welcome(calendar: &Calendar, env: &Env) -> Node {
    let mut nodes: Vec<Node> = Vec::new();
    let region = manage::home_region(env.locale());
    let name = env.t(&format!("region.{region}")).to_owned();
    nodes.push(empty(env.t("empty.title")).hint(env.t("empty.hint")).into());
    let subscribed = calendar.sources.iter().any(|source| source.host == HOLIDAY_HOST && source.name == name);
    let mut buttons: Vec<Node> = Vec::new();
    if !subscribed {
        let label = env.tf("empty.holidays", &[("region", &name)]);
        buttons.push(button(label).primary().busy(calendar.ui.draft.busy).on(Act::Subscribe).into());
    }
    buttons.push(button(env.t("empty.add")).on(Act::Manage(true)).into());
    nodes.push(row(buttons).wrap().into());
    if let Some(notice) = &calendar.ui.notice {
        let t = |key: &str| env.t(key).to_owned();
        nodes.push(text(sync::message(notice, &t)).tone(Tone::Warn).lines(4).into());
    }
    column(nodes).into()
}

pub(crate) fn look<'a>(calendar: &'a Calendar, env: &'a Env) -> Page<'a> {
    let now = env.now_ms() as i64;
    let shift = i64::from(calendar.offset()) * MINUTE_MS;
    let today = day_of(now + shift);
    Page {
        calendar,
        env,
        now,
        today,
        selected: calendar.ui.selected.unwrap_or(today),
        marks: calendar.marks(),
        shown: calendar.agenda(env.t("todo.calendar")),
        shift,
    }
}

pub fn page(calendar: &Calendar, env: &Env) -> Node {
    if calendar.ui.managing {
        return manage::view(calendar, env);
    }
    let view = look(calendar, env);
    let today = view.today;
    let none = calendar.source_count() == 0;
    let mut nodes: Vec<Node> = if none { vec![welcome(calendar, env)] } else { vec![view.status()] };
    if !none {
        nodes.extend(view.next_up());
        nodes.extend(view.problems());
        if let Some(notice) = &calendar.ui.notice {
            let t = |key: &str| env.t(key).to_owned();
            nodes.push(text(sync::message(notice, &t)).tone(Tone::Warn).lines(4).into());
        }
    } else {
        nodes.extend(view.next_up());
    }
    nodes.push(view.grid());
    nodes.push(view.agenda());
    if view.days().iter().any(|day| *day >= today) {
        nodes.push(view.todo_box());
    }
    column(nodes).into()
}

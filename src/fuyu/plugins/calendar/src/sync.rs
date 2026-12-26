use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use fuyu_contracts_planner::calendar::{CalendarV1, Changed, Event, Events, Problem as Reported, Source as Listed, Sources};
use fuyu_contracts_planner::calendar_source::CalendarSourceV1;
use fuyu_contracts_plugins::commands::{CommandsV1, Plugin as Installed};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Banner, Clock, IconSource, Level, Trail, button};
use fuyu_plugin::Cx;
use fuyu_system_base::timer::{After, At, Cancel, TimerV1};

use crate::agenda::{self, Filter, Shown};
use crate::alerts::{self, Eve};
use crate::civil::{MINUTE_MS, civil_from_days, date_string, day_of, parse_date, weekday};
use crate::fetch::{self, Fetched, Task};
use crate::model::{GRAPH, Problem, REFRESH_MS, STUCK_MS, Source, keep_nearest, read_window, trim_event};
use crate::serve::{INBOX_TIMER, REFRESH_TIMER, Sent, Shared, lock};
use crate::{Act, Calendar, Held};

pub const TRAIL: &str = "meeting";
pub const MEETING_BANNER: &str = "meeting";
pub const EVE_BANNER: &str = "eve";
pub const HEALTH_BANNER: &str = "health";
const NEXT_TIMER: &str = "next";
pub const SYNCING: &str = "calendar.syncing";

pub fn clock(shared: &Arc<Mutex<Shared>>) -> Arc<dyn Fn() -> i64 + Send + Sync> {
    let shared = Arc::clone(shared);
    Arc::new(move || lock(&shared).now)
}

pub fn message(problem: &Problem, t: &dyn Fn(&str) -> String) -> String {
    let key = format!("problem.{}", problem.code.trim_start_matches("calendar."));
    let mut text = t(&key);
    if text == key {
        text = t("problem.failed");
    }
    text.replace("{detail}", &problem.detail)
}

fn arm(id: &str, millis: i64, cx: &mut Cx<Act>) {
    let after = After::new(id.to_owned(), millis.max(1) as u64);
    let timer = cx.service::<TimerV1>();
    cx.send(async move { timer.after(Caller::default(), after).await });
}

fn cancel(id: &str, cx: &mut Cx<Act>) {
    let timer = cx.service::<TimerV1>();
    let cancel = Cancel::new(id.to_owned());
    cx.send(async move { timer.cancel(Caller::default(), cancel).await.map(drop) });
}

impl Calendar {
    fn fed(&self) -> bool {
        self.held.values().any(|held| !held.owner.is_empty())
    }

    pub fn round(&mut self, force: bool, cx: &mut Cx<Act>) {
        if self.sources.is_empty() && !self.fed() {
            self.reading.clear();
            if std::mem::take(&mut self.fetched_ms) != 0 {
                cancel(REFRESH_TIMER, cx);
            }
            return;
        }
        let now = cx.now_ms() as i64;
        if !self.reading.is_empty() && (0..STUCK_MS).contains(&(now - self.started_ms)) {
            return;
        }
        let complete = self.sources.iter().all(|source| self.held.contains_key(&source.id));
        let age = now - self.fetched_ms;
        if !force && complete && (0..REFRESH_MS).contains(&age) {
            let timer = cx.service::<TimerV1>();
            let after = After::new(REFRESH_TIMER.to_owned(), (REFRESH_MS - age) as u64);
            cx.send(async move { timer.ensure(Caller::default(), after).await.map(drop) });
            return;
        }
        self.started_ms = now;
        self.reading.clear();
        arm(REFRESH_TIMER, REFRESH_MS, cx);
        let window = read_window(now, self.offset, "");
        cx.publish(CalendarSourceV1::wanted(), &fuyu_contracts_planner::calendar_source::Window::new().with_from_ms(window.from).with_to_ms(window.to));
        if self.sources.is_empty() {
            self.fetched_ms = now;
        }
        for source in self.sources.clone() {
            if self.blocked.contains(&source.id) {
                continue;
            }
            self.reading.insert(source.id.clone());
            let task = Task {
                secret: self.secrets.get(&source.id).cloned(),
                window: read_window(now, self.offset, &source.host),
                offset: self.offset,
                source: source.clone(),
            };
            let services = Self::services(cx);
            cx.run(fetch::read(services, task, now), move |(outcome, secret)| Act::Read(source, outcome, secret));
        }
    }

    pub fn read_done(&mut self, source: Source, outcome: Result<Fetched, Problem>, secret: Option<String>, cx: &mut Cx<Act>) {
        let now = cx.now_ms() as i64;
        self.reading.remove(&source.id);
        if let Some(current) = self.sources.iter_mut().find(|current| current.id == source.id && current.same_account(&source)) {
            if let Some(secret) = secret {
                self.secrets.insert(source.id.clone(), secret);
            }
            let held = self.held.entry(source.id.clone()).or_default();
            match outcome {
                Ok(fetched) => {
                    held.events = fetched.events;
                    held.events.iter_mut().for_each(trim_event);
                    held.problem = None;
                    held.synced_ms = Some(now);
                    if !fetched.calendars.is_empty() {
                        current.calendars = fetched.calendars;
                    }
                    self.health.remove(&source.id);
                    self.dismissed.remove(&source.id);
                }
                Err(problem) => {
                    if matches!(problem.code.as_str(), "calendar.secretUnreadable" | "calendar.secretMissing") {
                        self.blocked.insert(source.id.clone());
                    }
                    if current.kind == GRAPH && problem.code == "calendar.graphReauth" {
                        self.secrets.remove(&source.id);
                    }
                    let window = read_window(now, self.offset, &current.host);
                    held.events.retain(|event| event.end_ms.max(event.start_ms + 1) > window.from && event.start_ms < window.to);
                    self.health.entry(source.id.clone()).or_default().failed(&problem.code, now);
                    held.problem = Some(problem);
                }
            }
        }
        if self.reading.is_empty() {
            self.fetched_ms = now;
            self.trim(now);
        }
    }

    fn trim(&mut self, now: i64) {
        let sources = &self.sources;
        self.held.retain(|key, held| !held.owner.is_empty() || sources.iter().any(|source| source.id == *key));
        keep_nearest(self.held.values_mut().map(|held| &mut held.events).collect(), now);
    }

    pub fn take_inbox(&mut self, cx: &mut Cx<Act>) {
        let now = cx.now_ms() as i64;
        let inbox = std::mem::take(&mut lock(&self.shared).inbox);
        cancel(INBOX_TIMER, cx);
        for sent in inbox {
            match sent {
                Sent::Put(owner, feed) => {
                    let held = self.held.entry(format!("plugin:{owner}/{}", feed.id)).or_default();
                    held.owner = owner;
                    held.name = feed.name.clone();
                    held.problem = feed.problem.map(|why| Problem::with("calendar.plugin", why));
                    if held.problem.is_none() || !feed.events.is_empty() {
                        held.events = feed.events;
                        for event in &mut held.events {
                            if event.calendar.is_empty() {
                                event.calendar.clone_from(&feed.name);
                            }
                            if event.all_day {
                                let shift = i64::from(self.offset) * MINUTE_MS;
                                event.start_ms = day_of(event.start_ms + shift) * crate::civil::DAY_MS;
                                event.end_ms = (day_of(event.end_ms + shift - 1) + 1) * crate::civil::DAY_MS;
                            }
                            trim_event(event);
                        }
                    }
                    if held.problem.is_none() {
                        held.synced_ms = Some(now);
                    }
                }
                Sent::Remove(owner, id) => {
                    self.held.remove(&format!("plugin:{owner}/{id}"));
                }
                Sent::Year(year, found) => {
                    self.years.insert(year, found);
                    while self.years.len() > 6 {
                        self.years.pop_first();
                    }
                }
            }
        }
        self.trim(now);
        if self.sources.is_empty() {
            if self.fetched_ms == 0 && self.fed() {
                self.fetched_ms = now;
            }
            self.round(false, cx);
        }
    }

    pub fn check_plugins(&mut self, cx: &mut Cx<Act>) {
        if !self.fed() && lock(&self.shared).feeds.is_empty() {
            return;
        }
        let commands = cx.service::<CommandsV1>();
        cx.run(async move { commands.plugins(Caller::default(), ()).await }, Act::Plugins);
    }

    pub fn keep_feeds_of(&mut self, installed: &[Installed]) {
        if installed.is_empty() {
            return;
        }
        let on = |owner: &str| installed.iter().any(|plugin| plugin.on && plugin.id == owner);
        self.held.retain(|_, held| held.owner.is_empty() || on(&held.owner));
        lock(&self.shared).keep_only(&on);
    }

    pub fn agenda(&self, todo_calendar: &str) -> Vec<Shown> {
        let mut todos = Vec::new();
        if self.prefs.timed_todos
            && let Some(today) = parse_date(&self.todos.date)
        {
            todos = agenda::todo_events(&self.todos.todos, today, self.offset, todo_calendar);
        }
        todos.extend(agenda::scheduled_events(&self.todos.scheduled, self.offset, todo_calendar, self.prefs.timed_todos));
        let filter = Filter { prefs: &self.prefs, hidden: &self.hidden, offset: self.offset };
        agenda::combine(self.held.values().flat_map(|held| held.events.iter()), todos, filter)
    }

    pub fn everything(&self) -> Vec<Shown> {
        let prefs = crate::model::Prefs { merge: false, domain: self.prefs.domain.clone(), ..Default::default() };
        let filter = Filter { prefs: &prefs, hidden: &[], offset: self.offset };
        agenda::combine(self.held.values().flat_map(|held| held.events.iter()), Vec::new(), filter)
    }

    pub fn marks(&self) -> BTreeMap<i64, agenda::Special> {
        agenda::marks(&self.everything(), self.offset)
    }

    pub fn join_target(&self, now: i64) -> Option<String> {
        let shown = self.agenda("");
        alerts::upcoming(&shown, &self.prefs, &self.quiet, now).and_then(|shown| shown.event.meeting_link.clone())
    }

    pub fn source_count(&self) -> usize {
        self.sources.len() + self.held.values().filter(|held| !held.owner.is_empty()).count()
    }

    fn share(&mut self, now: i64, cx: &mut Cx<Act>) {
        let everything = self.everything();
        let marks = agenda::marks(&everything, self.offset);
        let t = |key: &str| cx.t(key).to_owned();
        let mut problems = Vec::new();
        for source in &self.sources {
            let held = self.held.get(&source.id);
            let problem = match held {
                Some(held) => held.problem.clone(),
                None => Some(Problem::new(SYNCING)),
            };
            if let Some(problem) = problem {
                problems.push(Reported::new().with_source_id(source.id.clone()).with_message(message(&problem, &t)).with_reason(problem.code));
            }
        }
        for (key, held) in &self.held {
            if let Some(problem) = held.problem.as_ref().filter(|_| !held.owner.is_empty()) {
                problems.push(Reported::new().with_source_id(key.clone()).with_reason(problem.code.clone()).with_message(message(problem, &t)));
            }
        }
        let window = read_window(now, self.offset, "");
        let events: Vec<Event> = everything.into_iter().map(|shown| shown.event).collect();
        let listed = self.sources.iter().map(|s| Listed::new().with_id(s.id.clone()).with_kind(s.kind.clone()).with_name(s.name.clone()).with_host(s.host.clone()));
        let plugins = self.held.iter().filter(|(_, held)| !held.owner.is_empty()).map(|(key, held)| Listed::new()
            .with_id(key.clone())
            .with_kind("plugin".to_owned())
            .with_name(held.name.clone())
            .with_host(held.owner.clone()));
        let sources = Sources::new(listed.chain(plugins).collect());
        let fetched_at_ms = (self.fetched_ms != 0).then_some(self.fetched_ms);
        let fresh = Events::new()
            .with_events(events)
            .with_problems(problems)
            .with_fetched_at_ms(fetched_at_ms)
            .with_from_ms(window.from)
            .with_to_ms(window.to)
            .with_source_count(self.source_count() as u32);
        let changed = {
            let mut shared = lock(&self.shared);
            let changed = shared.events.events != fresh.events || shared.events.problems != fresh.problems;
            shared.events = fresh;
            shared.sources = sources;
            shared.window = fuyu_contracts_planner::calendar_source::Window::new().with_from_ms(window.from).with_to_ms(window.to);
            shared.marks = marks;
            shared.now = now;
            changed
        };
        if changed {
            cx.publish(CalendarV1::changed(), &Changed::new().with_fetched_at_ms(self.fetched_ms));
        }
    }

    pub fn settle(&mut self, cx: &mut Cx<Act>) {
        let now = cx.now_ms() as i64;
        self.share(now, cx);
        let shown = self.agenda(cx.t("todo.calendar"));
        self.bar(&shown, now, cx);
        self.meeting_banner(&shown, now, cx);
        self.eve_banner(now, cx);
        self.health_banner(now, cx);
        let health = self.health.values().cloned().collect::<Vec<_>>();
        match alerts::next_wake(&shown, &self.prefs, &self.quiet, health.into_iter(), now, self.offset) {
            Some(at) => {
                let at = At::new(NEXT_TIMER.to_owned(), at);
                let timer = cx.service::<TimerV1>();
                cx.send(async move { timer.at(Caller::default(), at).await });
            }
            None => cancel(NEXT_TIMER, cx),
        }
    }

    fn title_of(&self, shown: &Shown, cx: &Cx<Act>) -> String {
        if self.prefs.show_title && !shown.event.title.is_empty() {
            shown.event.title.clone()
        } else {
            cx.t("meeting.plain").to_owned()
        }
    }

    fn bar(&mut self, shown: &[Shown], now: i64, cx: &mut Cx<Act>) {
        let Some(next) = alerts::upcoming(shown, &self.prefs, &self.quiet, now) else {
            if self.ui.on_bar != Some(false) {
                self.ui.on_bar = Some(false);
                cx.hide_trail(TRAIL);
            }
            return;
        };
        let event = &next.event;
        let title = self.title_of(next, cx);
        let started = event.start_ms <= now;
        let to_end = started && self.prefs.hold_minutes == -1;
        let mut text = match self.prefs.format.as_str() {
            "compact" => String::new(),
            "timeTitle" => format!("{} {title}", crate::civil::clock(event.start_ms + i64::from(self.offset) * MINUTE_MS)),
            _ => title.clone(),
        };
        if started {
            let word = cx.t(if to_end { "meeting.left" } else { "meeting.started" });
            text = if text.is_empty() { word.to_owned() } else { format!("{text} · {word}") };
        }
        let time = if to_end {
            Some(Clock::Countdown(event.end_ms.max(0) as u64))
        } else {
            (!started).then(|| Clock::Countdown(event.start_ms.max(0) as u64))
        };
        let mut trail = Trail::new()
            .with_icon(Some(IconSource::Name("calendar".to_owned())))
            .with_text(text)
            .with_time(time)
            .with_level(Level::Active)
            .with_name(if event.meeting_link.is_some() { cx.tf("meeting.join_named", &[("title", &title)]) } else { title });
        if let Some(link) = &event.meeting_link {
            trail.on = fuyu_plugin::view::Action::of(&Act::Join(link.clone()));
        }
        self.ui.on_bar = Some(true);
        cx.trail(TRAIL, &trail);
    }

    fn meeting_banner(&mut self, shown: &[Shown], now: i64, cx: &mut Cx<Act>) {
        if let Some(key) = self.ui.shown_meeting.clone() {
            let over = shown.iter().find(|one| alerts::meeting_key(one) == key).is_none_or(|one| {
                now >= alerts::banner_window(&self.prefs, one.event.start_ms, one.event.end_ms).1
            });
            if over || !self.prefs.banner {
                self.ui.shown_meeting = None;
                cx.hide_banner(MEETING_BANNER);
            } else {
                return;
            }
        }
        let Some(due) = alerts::banner_due(shown, &self.prefs, &self.quiet, &self.reminded, now) else { return };
        let (event, key) = (&due.event, alerts::meeting_key(due));
        let left = event.start_ms - now;
        let body = if left > 0 {
            let minutes = (left + MINUTE_MS - 1) / MINUTE_MS;
            cx.tf("meeting.in", &[("n", &minutes)])
        } else {
            cx.t("meeting.started").to_owned()
        };
        let until = alerts::banner_window(&self.prefs, event.start_ms, event.end_ms).1;
        let mut banner = Banner::new()
            .with_title(self.title_of(due, cx))
            .with_body(body)
            .with_icon(Some(IconSource::Name("calendar".to_owned())))
            .with_level(Level::Urgent)
            .with_ttl_ms((until - now).max(1_000) as u64);
        if let Some(link) = &event.meeting_link {
            banner.buttons = vec![button(cx.t("meeting.join")).primary().on(Act::Join(link.clone()))];
        }
        cx.banner(MEETING_BANNER, &banner);
        self.reminded.push((key.clone(), event.start_ms));
        self.reminded.retain(|(_, start)| *start > now - 24 * 60 * MINUTE_MS);
        if self.reminded.len() > 256 {
            self.reminded.drain(..self.reminded.len() - 256);
        }
        self.ui.shown_meeting = Some(key);
    }

    fn eve_banner(&mut self, now: i64, cx: &mut Cx<Act>) {
        if !self.prefs.eve_reminder {
            return;
        }
        let local = now + i64::from(self.offset) * MINUTE_MS;
        let today = date_string(day_of(local));
        if self.eve_reminded == today {
            return;
        }
        let Some(eve) = alerts::holiday_eve(&self.marks(), local) else { return };
        let (title, body) = match eve {
            Eve::Work { day } => {
                let (_, month, date) = civil_from_days(day);
                let week = cx.t(&format!("week.{}", weekday(day))).to_owned();
                (cx.t("eve.work").to_owned(), cx.tf("eve.date", &[("month", &month), ("day", &date), ("week", &week)]))
            }
            Eve::Break { name, length, .. } if name.is_empty() => {
                (cx.t("eve.off").to_owned(), cx.tf("eve.days", &[("n", &length)]))
            }
            Eve::Break { name, length, .. } => {
                (cx.tf("eve.named", &[("name", &name)]), cx.tf("eve.days", &[("n", &length)]))
            }
        };
        let banner = Banner::new().with_title(title).with_body(body).with_icon(Some(IconSource::Name("calendar".to_owned())));
        cx.banner(EVE_BANNER, &banner);
        self.eve_reminded = today;
    }

    fn health_banner(&mut self, now: i64, cx: &mut Cx<Act>) {
        if let Some(id) = &self.ui.banner_health {
            if !self.health.contains_key(id) {
                self.ui.banner_health = None;
                cx.hide_banner(HEALTH_BANNER);
            }
            return;
        }
        let due = self.health.iter().find(|(id, health)| {
            health.persistent(now) && self.dismissed.get(*id) != Some(&health.signature())
        });
        let Some((id, health)) = due.map(|(id, health)| (id.clone(), health.clone())) else { return };
        let Some(source) = self.sources.iter().find(|source| source.id == id) else { return };
        let why = message(&Problem::new(&health.code), &|key| cx.t(key).to_owned());
        let banner = Banner::new()
            .with_title(cx.tf("health.title", &[("name", &source.name)]))
            .with_body(cx.tf("health.body", &[("why", &why), ("n", &health.failures)]))
            .with_icon(Some(IconSource::Name("calendar".to_owned())))
            .with_buttons(vec![button(cx.t("health.retry")).on(Act::Refresh)]);
        cx.banner(HEALTH_BANNER, &banner);
        self.dismissed.insert(id.clone(), health.signature());
        self.ui.banner_health = Some(id);
    }

    pub fn shown_time(&self, held: &Held, now: i64) -> Option<String> {
        let at = held.synced_ms?;
        let shift = i64::from(self.offset) * MINUTE_MS;
        let (day, today) = (day_of(at + shift), day_of(now + shift));
        let time = crate::civil::clock(at + shift);
        if day == today {
            return Some(time);
        }
        let (_, month, date) = civil_from_days(day);
        Some(format!("{month}/{date} {time}"))
    }
}

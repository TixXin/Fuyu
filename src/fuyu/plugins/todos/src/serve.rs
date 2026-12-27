use std::collections::BTreeMap;
use std::future::poll_fn;
use std::task::Poll;
use std::time::{SystemTime, UNIX_EPOCH};

use fuyu_contracts_planner::todos::{Add, Day, Id, List, Listing, Range, Todo as Shown, Todos, Update};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Handle};

use crate::book::New;
use crate::item::{MAX_EXTERNAL_ID, Todo, clean_note, clean_source, clean_title};
use crate::{Act, Core, Shared, day, lock};

const MOST_FOCUS: u32 = 600;

pub struct Server {
    pub core: Shared,
    pub handle: Handle<Act>,
}

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

fn bad(message: &str) -> Failure {
    Failure::new(Failure::BAD_PARAMS, message)
}

fn missing() -> Failure {
    Failure::new(Failure::NOT_FOUND, "Todo not found.")
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

fn count(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

pub fn shown(todo: &Todo, date: &str, archived: bool) -> Shown {
    Shown::new(todo.id.clone(), todo.title.clone())
        .with_completed(todo.completed)
        .with_date(date.to_owned())
        .with_project(todo.project.clone())
        .with_priority(todo.priority.clone())
        .with_time(todo.time_key())
        .with_deadline(todo.deadline.clone())
        .with_note(Some(todo.note.clone()).filter(|note| !note.is_empty()))
        .with_repeats(todo.repeat.is_some())
        .with_subtasks_total(count(todo.subtasks.len()))
        .with_subtasks_done(count(todo.subtasks_done()))
        .with_started_at(todo.started_at)
        .with_focus_minutes(todo.focus_minutes)
        .with_source(todo.source.clone())
        .with_external_id(todo.external_id.clone())
        .with_archived(archived)
}

fn found(core: &Core, id: &str) -> Result<Shown, Failure> {
    let todo = core.book.find(id).ok_or_else(missing)?;
    let date = todo.planned.as_deref().filter(|_| core.book.is_scheduled(id)).unwrap_or(&core.book.today);
    Ok(shown(todo, date, false))
}

fn scheduled(core: &Core) -> impl Iterator<Item = Shown> {
    core.book.later.iter().map(|todo| shown(todo, todo.planned.as_deref().unwrap_or(&core.book.today), false))
}

pub fn listing(core: &Core, request: &List) -> Result<Listing, Failure> {
    if request.external_id.is_some() && request.source.is_none() {
        return Err(bad("externalId needs source"));
    }
    let today = core.book.today.clone();
    let date = request.date.clone().unwrap_or_else(|| today.clone());
    if !day::valid(&date) {
        return Err(bad("the date is not YYYY-MM-DD"));
    }
    let mut listing = Listing::new().with_date(date.clone());
    if date == today {
        listing.todos = core.book.live.iter().map(|todo| shown(todo, &today, false)).collect();
        listing.scheduled = scheduled(core).collect();
        listing.active = core.book.latest_started().map(|todo| todo.id.clone());
    } else if date > today {
        listing.scheduled = scheduled(core).filter(|todo| todo.date == date).collect();
    } else {
        let record =
            core.book.past.get(&date).ok_or_else(|| Failure::new(Failure::NOT_FOUND, "Nothing was archived for that day."))?;
        listing.todos = record.iter().map(|todo| shown(todo, &date, true)).collect();
    }
    let wanted = |todo: &Shown| {
        request.source.as_ref().is_none_or(|source| todo.source.as_ref() == Some(source))
            && request.external_id.as_ref().is_none_or(|id| todo.external_id.as_ref() == Some(id))
    };
    listing.todos.retain(wanted);
    listing.scheduled.retain(wanted);
    Ok(listing)
}

pub fn days(core: &Core, range: &Range) -> Result<Vec<Day>, Failure> {
    if !day::valid(&range.from) || !day::valid(&range.to) || range.from > range.to {
        return Err(bad("from and to are dates, from first"));
    }
    let inside = |date: &str| date >= range.from.as_str() && date <= range.to.as_str();
    let mut days: BTreeMap<String, Day> = BTreeMap::new();
    let mut tally = |date: &str, completed: bool, archived: bool| {
        if inside(date) {
            let found = days.entry(date.to_owned()).or_insert_with(|| Day::new().with_date(date.to_owned()).with_archived(archived));
            found.total += 1;
            found.completed += u32::from(completed);
        }
    };
    for (date, record) in core.book.past.iter().filter(|(date, _)| **date < core.book.today) {
        record.iter().for_each(|todo| tally(date, todo.completed, true));
    }
    core.book.live.iter().for_each(|todo| tally(&core.book.today, todo.completed, false));
    core.book.later.iter().for_each(|todo| tally(todo.planned.as_deref().unwrap_or_default(), false, false));
    Ok(days.into_values().collect())
}

pub fn update(core: &mut Core, request: Update, at: i64) -> Result<Shown, Failure> {
    let id = request.id.as_str();
    let todo = core.book.find(id).ok_or_else(missing)?;
    let title = match &request.title {
        Some(title) => Some(clean_title(title).ok_or_else(|| bad("the title is empty"))?),
        None => None,
    };
    let valid_or_empty = |date: &Option<String>| date.as_deref().is_none_or(|date| date.is_empty() || day::valid(date));
    if !valid_or_empty(&request.deadline) || !request.date.as_deref().is_none_or(day::valid) {
        return Err(bad("a date is not YYYY-MM-DD"));
    }
    if request.time.as_deref().is_some_and(|time| !time.is_empty() && day::clock(time).is_none()) {
        return Err(bad("the time is not HH:MM"));
    }
    if request.add_focus_minutes.is_some_and(|minutes| minutes == 0 || minutes > MOST_FOCUS) {
        return Err(bad("focus time is 1 to 600 minutes"));
    }
    let later = request.date.as_deref().is_some_and(|date| date > core.book.today.as_str());
    let completed = request.completed.unwrap_or(todo.completed);
    if later && (completed || request.add_focus_minutes.is_some()) {
        return Err(bad("a completed or focused todo cannot move to a later day"));
    }
    let stays_scheduled = core.book.is_scheduled(id) && (later || request.date.is_none());
    if stays_scheduled && (request.completed == Some(true) || request.add_focus_minutes.is_some()) {
        return Err(bad("a scheduled todo cannot be completed; move it to today first"));
    }
    if let Some(date) = &request.date {
        core.book.reschedule(id, date);
    }
    if let Some(done) = request.completed {
        core.book.set_completed(id, done, &core.marks, at);
    }
    let project = request.project.as_deref().map(|name| core.book.keep_project(name));
    if let Some(todo) = core.book.find_mut(id) {
        if let Some(title) = title {
            todo.title = title;
        }
        if let Some(project) = project {
            todo.project = project;
        }
        if let Some(note) = &request.note {
            todo.note = clean_note(note);
        }
        if let Some(deadline) = request.deadline {
            todo.deadline = Some(deadline).filter(|date| !date.is_empty());
        }
        if let Some(time) = &request.time {
            todo.set_time(time);
        }
        if let Some(minutes) = request.add_focus_minutes {
            let asked = i64::from(minutes);
            let since = todo.focused_at.filter(|last| *last <= at).map(|last| (at - last + 30_000) / 60_000);
            let credited = since.map_or(asked, |since| asked.min(since));
            todo.focus_minutes = todo.focus_minutes.saturating_add(u32::try_from(credited).unwrap_or(0)).min(1_000_000);
            todo.focused_at = Some(at);
        }
    }
    found(core, id)
}

pub fn add(core: &mut Core, request: Add, at: i64) -> Result<Shown, Failure> {
    let source = match &request.source {
        Some(source) => Some(clean_source(source).ok_or_else(|| bad("source is lower case letters, digits and -"))?),
        None => None,
    };
    let external = request.external_id.filter(|id| !id.is_empty());
    if external.as_ref().is_some_and(|id| source.is_none() || id.chars().count() > MAX_EXTERNAL_ID) {
        return Err(bad("externalId needs source and is at most 128 characters"));
    }
    let known = external.as_ref().and_then(|external| {
        let same = |todo: &&Todo| todo.source == source && todo.external_id.as_ref() == Some(external);
        core.book.live.iter().chain(&core.book.later).find(same).map(|todo| todo.id.clone())
    });
    if let Some(id) = known {
        let change = Update::new(id)
            .with_title(Some(request.title))
            .with_project(request.project)
            .with_note(request.note)
            .with_deadline(request.deadline)
            .with_date(request.date)
            .with_time(request.time);
        return update(core, change, at);
    }
    if request.date.as_deref().is_some_and(|date| !day::valid(date) || date < core.book.today.as_str()) {
        return Err(bad("the date is today or later"));
    }
    if request.deadline.as_deref().is_some_and(|date| !date.is_empty() && !day::valid(date)) {
        return Err(bad("the deadline is not YYYY-MM-DD"));
    }
    let new = New {
        title: request.title,
        project: request.project,
        priority: request.priority,
        note: request.note.unwrap_or_default(),
        deadline: request.deadline,
        date: request.date,
        time: request.time,
        repeat: None,
        source,
        external_id: external,
    };
    let mut rules = core.rules.clone();
    rules.insert_top = true;
    let id = core.book.add(new, &rules, &core.marks, at).ok_or_else(|| bad("the title is empty"))?;
    found(core, &id)
}

impl Server {
    async fn read<T>(&self, look: impl FnOnce(&Core) -> Result<T, Failure>) -> Result<T, Failure> {
        poll_fn(|_| if lock(&self.core).reading { Poll::Pending } else { Poll::Ready(()) }).await;
        let core = lock(&self.core);
        if !core.ready {
            return Err(Failure::new(Failure::NOT_READY, "the todos are still being read"));
        }
        look(&core)
    }

    async fn change<T>(&self, make: impl FnOnce(&mut Core) -> Result<T, Failure>) -> Result<T, Failure> {
        self.read(|_| Ok(())).await?;
        let made = make(&mut lock(&self.core))?;
        self.handle.post(Act::Touched);
        Ok(made)
    }
}

impl Todos for Server {
    fn list(&self, _caller: Caller, request: List) -> Answer<'_, Listing> {
        Box::pin(self.read(move |core| listing(core, &request)))
    }

    fn get(&self, _caller: Caller, request: Id) -> Answer<'_, Shown> {
        Box::pin(self.read(move |core| found(core, &request.id)))
    }

    fn days(&self, _caller: Caller, request: Range) -> Answer<'_, Vec<Day>> {
        Box::pin(self.read(move |core| days(core, &request)))
    }

    fn add(&self, _caller: Caller, request: Add) -> Answer<'_, Shown> {
        Box::pin(self.change(move |core| add(core, request, now())))
    }

    fn update(&self, _caller: Caller, request: Update) -> Answer<'_, Shown> {
        Box::pin(self.change(move |core| update(core, request, now())))
    }

    fn remove(&self, _caller: Caller, request: Id) -> Answer<'_, ()> {
        Box::pin(self.change(move |core| core.book.remove(&request.id).map(drop).ok_or_else(missing)))
    }
}

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_contracts_planner::todos::Priority;

use crate::day;
use crate::item::{MAX_PROJECTS, MAX_SUBTASKS, Repeat, Subtask, Todo, clean_note, clean_project, clean_title};
use crate::repeat::{self, Marks};
use crate::settings::Rules;

const GONE_DAYS: i32 = 90;
const AHEAD_DAYS: i32 = 31;

pub type Record = Arc<Vec<Todo>>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    pub today: String,
    pub live: Vec<Todo>,
    pub later: Vec<Todo>,
    pub past: BTreeMap<String, Record>,
    pub projects: Vec<String>,
    pub pinned: BTreeSet<String>,
    pub gone: BTreeMap<String, String>,
    pub serial: u64,
    pub imported: bool,
}

#[derive(Clone, Debug, Default)]
pub struct New {
    pub title: String,
    pub project: Option<String>,
    pub priority: Option<Priority>,
    pub note: String,
    pub deadline: Option<String>,
    pub date: Option<String>,
    pub time: Option<String>,
    pub repeat: Option<Repeat>,
    pub source: Option<String>,
    pub external_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Removed {
    pub todo: Todo,
    pub scheduled: bool,
    pub at: usize,
}

fn cadence(todo: &Todo) -> (String, Option<String>, Option<Repeat>) {
    let repeat = todo.repeat.clone().map(|repeat| Repeat { remaining: None, ..repeat });
    (todo.title.clone(), todo.project.clone(), repeat)
}

impl Book {
    pub fn id(&mut self, now: i64) -> String {
        self.serial += 1;
        format!("t{now:x}-{:x}", self.serial)
    }

    pub fn find(&self, id: &str) -> Option<&Todo> {
        self.live.iter().chain(&self.later).find(|todo| todo.id == id)
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Todo> {
        self.live.iter_mut().chain(self.later.iter_mut()).find(|todo| todo.id == id)
    }

    pub fn is_scheduled(&self, id: &str) -> bool {
        self.later.iter().any(|todo| todo.id == id)
    }

    pub fn open_count(&self) -> usize {
        self.live.iter().filter(|todo| !todo.completed).count()
    }

    pub fn latest_started(&self) -> Option<&Todo> {
        self.live.iter().filter(|todo| todo.started()).max_by_key(|todo| todo.started_at)
    }

    pub(crate) fn sort_later(&mut self) {
        self.later.sort_by(|left, right| (&left.planned, left.created_at).cmp(&(&right.planned, right.created_at)));
    }

    pub fn keep_project(&mut self, name: &str) -> Option<String> {
        let name = clean_project(name)?;
        if !self.projects.contains(&name) && self.projects.len() < MAX_PROJECTS {
            self.projects.push(name.clone());
        }
        Some(name)
    }

    pub fn drop_project(&mut self, name: &str) {
        self.projects.retain(|known| known != name);
        self.pinned.remove(name);
        for todo in self.live.iter_mut().chain(self.later.iter_mut()) {
            if todo.project.as_deref() == Some(name) {
                todo.project = None;
            }
        }
    }

    fn order_projects(&mut self) {
        let pinned = &self.pinned;
        let (mut top, mut rest): (Vec<String>, Vec<String>) =
            std::mem::take(&mut self.projects).into_iter().partition(|name| pinned.contains(name));
        top.append(&mut rest);
        self.projects = top;
    }

    pub fn pin_project(&mut self, name: &str) {
        if !self.projects.iter().any(|known| known == name) {
            return;
        }
        if !self.pinned.remove(name) {
            self.pinned.insert(name.to_owned());
        }
        self.order_projects();
    }

    pub fn move_project(&mut self, name: &str, by: i32) {
        let Some(at) = self.projects.iter().position(|known| known == name) else {
            return;
        };
        let to = i32::try_from(at).unwrap_or(0).saturating_add(by).max(0);
        let name = self.projects.remove(at);
        let to = usize::try_from(to).unwrap_or(0).min(self.projects.len());
        self.projects.insert(to, name);
        self.order_projects();
    }

    pub fn move_project_before(&mut self, name: &str, before: Option<&str>) {
        if before == Some(name) {
            return;
        }
        let Some(at) = self.projects.iter().position(|known| known == name) else {
            return;
        };
        let moved = self.projects.remove(at);
        let to = before.and_then(|target| self.projects.iter().position(|known| known == target)).unwrap_or(self.projects.len());
        self.projects.insert(to, moved);
        self.order_projects();
    }

    pub fn reset_projects(&mut self) {
        self.projects.clear();
        self.pinned.clear();
        for todo in self.live.iter_mut().chain(self.later.iter_mut()) {
            todo.project = None;
        }
    }

    pub fn clear_past(&mut self) {
        self.past.clear();
    }

    pub fn add(&mut self, new: New, rules: &Rules, marks: &Marks, now: i64) -> Option<String> {
        let title = clean_title(&new.title)?;
        let id = self.id(now);
        let project = new.project.as_deref().and_then(|name| self.keep_project(name));
        let repeat = new.repeat.map(repeat::normalize);
        let mut date = new.date.filter(|date| day::valid(date) && date.as_str() > self.today.as_str());
        if date.is_none()
            && let Some(repeat) = &repeat
        {
            let aligned = repeat::align(&self.today, repeat, marks);
            date = (aligned > self.today).then_some(aligned);
        }
        let todo = Todo {
            id: id.clone(),
            title,
            created_at: now,
            project,
            priority: new.priority,
            note: clean_note(&new.note),
            deadline: new.deadline.filter(|date| day::valid(date)),
            time: new.time.filter(|time| day::clock(time).is_some()),
            repeat,
            source: new.source,
            external_id: new.external_id,
            planned: date.clone(),
            ..Todo::default()
        };
        if date.is_some() {
            self.later.push(todo);
            self.sort_later();
        } else if rules.insert_top {
            self.live.insert(0, todo);
        } else {
            self.live.push(todo);
        }
        Some(id)
    }

    pub fn reschedule(&mut self, id: &str, date: &str) -> bool {
        if !day::valid(date) {
            return false;
        }
        let future = date > self.today.as_str();
        if let Some(at) = self.later.iter().position(|todo| todo.id == id) {
            if future {
                self.later[at].planned = Some(date.to_owned());
                self.sort_later();
            } else {
                let mut todo = self.later.remove(at);
                todo.planned = None;
                self.live.insert(0, todo);
            }
            return true;
        }
        let Some(at) = self.live.iter().position(|todo| todo.id == id) else {
            return false;
        };
        if !future {
            return true;
        }
        if self.live[at].completed {
            return false;
        }
        let mut todo = self.live.remove(at);
        todo.stop();
        todo.carried_from = None;
        todo.planned = Some(date.to_owned());
        self.later.push(todo);
        self.sort_later();
        true
    }

    fn pending(&self, todo: &Todo, after: &str) -> bool {
        self.later.iter().any(|other| {
            other.planned.as_deref().is_some_and(|date| date > after)
                && (todo.series.is_some() && other.series == todo.series || cadence(other) == cadence(todo))
        })
    }

    fn follow(&mut self, todo: &Todo, from: &str, marks: &Marks, now: i64) -> Option<String> {
        let current = todo.repeat.as_ref()?;
        let series = todo.series.clone().unwrap_or_else(|| todo.id.clone());
        let mut seeded = todo.clone();
        seeded.series = Some(series.clone());
        if self.pending(&seeded, from) {
            return None;
        }
        let next = repeat::step(current)?;
        let date = repeat::next(from, current, marks)?;
        let id = self.id(now);
        self.later.push(Todo {
            id: id.clone(),
            title: todo.title.clone(),
            created_at: now,
            project: todo.project.clone(),
            priority: todo.priority.clone(),
            color: todo.color,
            repeat: Some(next),
            time: todo.time.clone(),
            series: Some(series),
            planned: Some(date),
            ..Todo::default()
        });
        self.sort_later();
        Some(id)
    }

    pub fn set_completed(&mut self, id: &str, completed: bool, marks: &Marks, now: i64) -> bool {
        let Some(at) = self.live.iter().position(|todo| todo.id == id) else {
            return false;
        };
        if self.live[at].completed == completed {
            return false;
        }
        self.live[at].completed = completed;
        if completed {
            self.live[at].stop();
            let todo = self.live[at].clone();
            let today = self.today.clone();
            let spawned = self.follow(&todo, &today, marks, now);
            if let Some(todo) = self.find_mut(id) {
                if spawned.is_some() {
                    todo.series.get_or_insert_with(|| id.to_owned());
                }
                todo.spawned = spawned;
            }
        } else if let Some(spawned) = self.live[at].spawned.take() {
            self.later.retain(|other| {
                other.id != spawned || !other.note.is_empty() || !other.subtasks.is_empty() || other.focus_minutes > 0
            });
        }
        true
    }

    pub fn toggle_started(&mut self, id: &str, now: i64) -> bool {
        let Some(todo) = self.live.iter_mut().find(|todo| todo.id == id && !todo.completed) else {
            return false;
        };
        if todo.started_at.is_some() {
            todo.stop();
        } else {
            todo.started_at = Some(now);
        }
        true
    }

    pub fn start_subtask(&mut self, id: &str, subtask: &str, now: i64) {
        let Some(todo) = self.live.iter_mut().find(|todo| todo.id == id && !todo.completed) else {
            return;
        };
        if todo.active_subtask.as_deref() == Some(subtask) {
            todo.stop();
        } else if todo.subtasks.iter().any(|known| known.id == subtask && !known.completed) {
            todo.active_subtask = Some(subtask.to_owned());
            todo.started_at = Some(todo.started_at.unwrap_or(now));
        }
    }

    pub fn add_subtask(&mut self, id: &str, title: &str, rules: &Rules, marks: &Marks, now: i64) {
        let Some(title) = clean_title(title) else {
            return;
        };
        let subtask = self.id(now);
        let Some(todo) = self.find_mut(id) else {
            return;
        };
        if todo.subtasks.len() >= MAX_SUBTASKS {
            return;
        }
        todo.subtasks.push(Subtask { id: subtask, title, completed: false });
        if rules.auto_complete && todo.completed {
            self.set_completed(id, false, marks, now);
        }
    }

    pub fn set_subtask(&mut self, id: &str, subtask: &str, completed: bool, rules: &Rules, marks: &Marks, now: i64) {
        let Some(todo) = self.find_mut(id) else {
            return;
        };
        let Some(found) = todo.subtasks.iter_mut().find(|known| known.id == subtask) else {
            return;
        };
        found.completed = completed;
        if completed && todo.active_subtask.as_deref() == Some(subtask) {
            todo.active_subtask = None;
        }
        let all = todo.subtasks.iter().all(|known| known.completed);
        if rules.auto_complete {
            self.set_completed(id, all, marks, now);
        }
    }

    pub fn remove_subtask(&mut self, id: &str, subtask: &str, rules: &Rules, marks: &Marks, now: i64) {
        let Some(todo) = self.find_mut(id) else {
            return;
        };
        todo.subtasks.retain(|known| known.id != subtask);
        if todo.active_subtask.as_deref() == Some(subtask) {
            todo.active_subtask = None;
        }
        let all = !todo.subtasks.is_empty() && todo.subtasks.iter().all(|known| known.completed);
        if rules.auto_complete && all {
            self.set_completed(id, true, marks, now);
        }
    }

    pub fn set_repeat(&mut self, id: &str, repeat: Option<Repeat>, marks: &Marks) {
        let repeat = repeat.map(repeat::normalize);
        let today = self.today.clone();
        let Some(todo) = self.find_mut(id) else {
            return;
        };
        let anchor = |repeat: &Option<Repeat>| repeat.as_ref().map(|r| (r.kind, r.weekdays.clone(), r.month, r.month_day));
        let moved = anchor(&todo.repeat) != anchor(&repeat);
        todo.repeat = repeat.clone();
        let Some(repeat) = repeat.filter(|_| moved) else {
            return;
        };
        let touched =
            todo.completed || todo.started_at.is_some() || todo.focus_minutes > 0 || todo.subtasks.iter().any(|s| s.completed);
        let from = todo.planned.clone().unwrap_or_else(|| today.clone());
        let to = repeat::align(&from, &repeat, marks);
        if to != from && (todo.planned.is_some() || !touched) {
            self.reschedule(id, &to);
        }
    }

    pub fn remove(&mut self, id: &str) -> Option<Removed> {
        let (scheduled, at) = match self.live.iter().position(|todo| todo.id == id) {
            Some(at) => (false, at),
            None => (true, self.later.iter().position(|todo| todo.id == id)?),
        };
        let todo = if scheduled { self.later.remove(at) } else { self.live.remove(at) };
        self.gone.insert(todo.id.clone(), self.today.clone());
        self.gone.insert(crate::synced::sync_id(&todo).to_owned(), self.today.clone());
        Some(Removed { todo, scheduled, at })
    }

    pub fn restore(&mut self, removed: Removed) {
        self.gone.remove(&removed.todo.id);
        self.gone.remove(crate::synced::sync_id(&removed.todo));
        if self.find(&removed.todo.id).is_some() {
            return;
        }
        let list = if removed.scheduled { &mut self.later } else { &mut self.live };
        list.insert(removed.at.min(list.len()), removed.todo);
        self.sort_later();
    }

    pub fn move_before(&mut self, id: &str, before: Option<&str>) {
        if before == Some(id) {
            return;
        }
        let Some(at) = self.live.iter().position(|todo| todo.id == id) else {
            return;
        };
        let todo = self.live.remove(at);
        let to = before.and_then(|before| self.live.iter().position(|todo| todo.id == before)).unwrap_or(self.live.len());
        self.live.insert(to, todo);
    }

    pub fn move_to_project(&mut self, id: &str, project: Option<&str>, before: Option<&str>) {
        let project = project.and_then(|name| self.keep_project(name));
        let Some(at) = self.live.iter().position(|todo| todo.id == id) else {
            return;
        };
        if before == Some(id) {
            self.live[at].project = project;
            return;
        }
        let mut todo = self.live.remove(at);
        todo.project = project;
        let to = before.and_then(|before| self.live.iter().position(|todo| todo.id == before)).unwrap_or(self.live.len());
        self.live.insert(to, todo);
    }

    pub fn clear_done(&mut self) {
        let done: Vec<String> = self.live.iter().filter(|todo| todo.completed).map(|todo| todo.id.clone()).collect();
        for id in done {
            self.remove(&id);
        }
    }

    pub fn roll(&mut self, today: &str, rules: &Rules, marks: &Marks, now: i64) -> Option<String> {
        if !day::valid(today) {
            return None;
        }
        if self.today.is_empty() {
            self.today = today.to_owned();
        }
        let finished = if today > self.today.as_str() {
            Some(self.forward(today, rules, marks, now))
        } else {
            if today < self.today.as_str() {
                self.back(today);
            }
            None
        };
        self.promote();
        finished
    }

    fn forward(&mut self, today: &str, rules: &Rules, marks: &Marks, now: i64) -> String {
        let ended = std::mem::replace(&mut self.today, today.to_owned());
        if !self.live.is_empty() {
            let ids: BTreeSet<&str> = self.live.iter().map(|todo| todo.id.as_str()).collect();
            let record = Arc::make_mut(self.past.entry(ended.clone()).or_default());
            record.retain(|old| !ids.contains(old.id.as_str()));
            record.extend(self.live.iter().cloned());
        }
        if !rules.carry_over {
            let left: Vec<Todo> = self.live.iter().filter(|todo| !todo.completed && todo.repeat.is_some()).cloned().collect();
            for todo in left {
                let mut from = ended.clone();
                for _ in 0..1_000 {
                    let Some(next) = todo.repeat.as_ref().and_then(|repeat| repeat::next(&from, repeat, marks)) else {
                        break;
                    };
                    if next.as_str() >= today {
                        break;
                    }
                    from = next;
                }
                self.follow(&todo, &from, marks, now);
            }
        }
        self.live.retain(|todo| rules.carry_over && !todo.completed);
        for todo in &mut self.live {
            todo.carried_from.get_or_insert_with(|| ended.clone());
            todo.stop();
            todo.focus_minutes = 0;
            todo.focused_at = None;
            todo.spawned = None;
        }
        if rules.keep_days > 0 {
            let cutoff = day::add(&ended, -rules.keep_days);
            self.past.retain(|date, _| *date >= cutoff);
        }
        let stale = day::add(today, -GONE_DAYS);
        self.gone.retain(|_, date| *date >= stale);
        ended
    }

    fn back(&mut self, today: &str) {
        self.today = today.to_owned();
        let until = day::add(today, AHEAD_DAYS);
        let ahead: Vec<String> = self.past.range(today.to_owned()..=until).map(|(date, _)| date.clone()).collect();
        for date in ahead {
            for mut todo in Arc::unwrap_or_clone(self.past.remove(&date).unwrap_or_default()) {
                if self.gone.contains_key(&todo.id) {
                    continue;
                }
                match self.find_mut(&todo.id) {
                    Some(there) => there.focus_minutes = there.focus_minutes.saturating_add(todo.focus_minutes),
                    None => {
                        todo.planned = None;
                        self.live.push(todo);
                    }
                }
            }
        }
        let early: Vec<String> = self
            .live
            .iter()
            .filter(|todo| !todo.completed && todo.planned.as_deref().is_some_and(|date| date > today))
            .map(|todo| todo.id.clone())
            .collect();
        for id in early {
            if let Some(at) = self.live.iter().position(|todo| todo.id == id) {
                let mut todo = self.live.remove(at);
                todo.stop();
                todo.carried_from = None;
                self.later.push(todo);
            }
        }
        for todo in &mut self.live {
            if todo.carried_from.as_deref().is_some_and(|from| from >= today) {
                todo.carried_from = None;
            }
        }
        self.sort_later();
    }

    fn promote(&mut self) {
        let today = self.today.clone();
        let due = |todo: &Todo| todo.planned.as_deref().is_none_or(|date| date <= today.as_str());
        if !self.later.iter().any(due) {
            return;
        }
        let (ready, waiting): (Vec<Todo>, Vec<Todo>) = std::mem::take(&mut self.later).into_iter().partition(due);
        self.later = waiting;
        let ids: BTreeSet<&str> = ready.iter().map(|todo| todo.id.as_str()).collect();
        self.live.retain(|todo| !ids.contains(todo.id.as_str()));
        self.live.splice(0..0, ready);
    }
}

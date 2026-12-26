use fuyu_contracts_sync::data::{Offer, SyncDataV1, TODOS};
use fuyu_plugin::api::Caller;
use std::sync::Arc;

use fuyu_contracts_planner::holidays::{Between, HolidaysV1};
use fuyu_contracts_planner::notes::{Ask, NotesV1};
use fuyu_contracts_planner::todos::{Changed, TodosV1};
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::timer::{After, At, Cancel, Every, TimerV1, retry_after};
use fuyu_system_data::db::DbV1;

use crate::item::{self, RepeatKind};
use crate::remind::{self, Wanted};
use crate::{Act, DIGEST_TIMER, FOCUS_TIMER, Focus, HOLIDAY_DAYS, MINUTE, SPIN_TIMER, SAVE_TIMER, Todos, bar, day, export, lock, now, store};

pub(crate) fn offer(cx: &mut Cx<Act>) {
    let sync = cx.service::<SyncDataV1>();
    let store = Offer { store: TODOS.to_owned() };
    cx.send(async move { sync.offer(Caller::default(), store).await.map(drop) });
}

impl Todos {
    pub(crate) fn roll(&mut self, cx: &mut Cx<Act>) {
        let at = now(cx);
        let finished = {
            let mut guard = lock(&self.core);
            let core = &mut *guard;
            let today = day::logical(at, self.offset, core.rules.day_start);
            if core.book.today == today {
                None
            } else {
                self.asked_holidays = None;
                core.book.roll(&today, &core.rules, &core.marks, at)
            }
        };
        if let Some(date) = finished {
            let todos = lock(&self.core).book.past.get(&date).cloned().unwrap_or_default();
            if !todos.is_empty() {
                self.export(cx, date, &todos);
            }
        }
    }

    pub(crate) fn export(&mut self, cx: &mut Cx<Act>, date: String, todos: &[item::Todo]) {
        let stored: String = cx.setting("saveDirectory");
        if stored.trim().is_empty() {
            return;
        }
        let list = export::document(todos, export::Parts::read(cx), cx, now(cx));
        let fs = cx.service::<export::DiskV1>();
        let notes = cx.service::<NotesV1>();
        cx.run(
            async move {
                let ask = Ask { date: Some(date.clone()) };
                let note = notes.get(Default::default(), ask).await.map(|daily| daily.note).unwrap_or_default();
                let note = note.trim_end().to_owned();
                let content = [list, note].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n");
                export::save(fs, stored, date, content).await
            },
            Act::Exported,
        );
    }

    pub(crate) fn holidays(&mut self, cx: &mut Cx<Act>) {
        let today = {
            let core = lock(&self.core);
            let workdays = |todo: &item::Todo| todo.repeat.as_ref().is_some_and(|repeat| repeat.kind == RepeatKind::Workdays);
            let needed = core.rules.holiday_aware && core.book.live.iter().chain(&core.book.later).any(workdays);
            needed.then(|| core.book.today.clone())
        };
        let Some(today) = today.filter(|today| self.asked_holidays.as_ref() != Some(today)) else {
            return;
        };
        self.asked_holidays = Some(today.clone());
        let holidays = cx.service::<HolidaysV1>();
        let between = Between { to: day::add(&today, HOLIDAY_DAYS), from: day::add(&today, -31) };
        cx.run(async move { holidays.days(Default::default(), between).await }, Act::Holidays);
    }

    pub(crate) fn credit(&mut self, at: i64, full: bool) {
        let Some(focus) = self.focus.take() else {
            return;
        };
        let spent = if full { i64::from(focus.minutes) } else { (at - focus.from + MINUTE / 2).div_euclid(MINUTE) };
        let minutes = u32::try_from(spent.clamp(0, i64::from(focus.minutes))).unwrap_or(0);
        if let Some(todo) = lock(&self.core).book.live.iter_mut().find(|todo| todo.id == focus.id) {
            todo.focus_minutes = todo.focus_minutes.saturating_add(minutes).min(1_000_000);
            todo.focused_at = Some(at);
        }
    }

    pub(crate) fn focusing(&mut self, cx: &mut Cx<Act>, before: Option<&str>) {
        let started = lock(&self.core).book.latest_started().map(|todo| (todo.id.clone(), todo.title.clone()));
        let started_id = started.as_ref().map(|started| started.0.as_str());
        if self.focus.as_ref().is_some_and(|focus| Some(focus.id.as_str()) != started_id) {
            self.credit(now(cx), false);
            let timer = cx.service::<TimerV1>();
            cx.send(async move { timer.cancel(Default::default(), Cancel { id: FOCUS_TIMER.into() }).await.map(drop) });
        }
        if started_id == before || !cx.setting::<bool>("focusTimerEnabled") {
            return;
        }
        let Some((id, title)) = started else {
            return;
        };
        let minutes: u32 = cx.setting("focusTimerMinutes");
        let minutes = if minutes == 0 { 25 } else { minutes.clamp(5, 120) };
        self.focus = Some(Focus { id, from: now(cx), minutes });
        let notice = fuyu_system_base::timer::Notice {
            title: cx.t("notice.focus").to_owned(),
            body: title,
            snooze: true,
            ..Default::default()
        };
        let after = After { id: FOCUS_TIMER.into(), millis: u64::from(minutes) * 60_000, notice: Some(notice) };
        let timer = cx.service::<TimerV1>();
        cx.send(async move { timer.after(Default::default(), after).await });
    }

    pub(crate) fn arm(&mut self, cx: &mut Cx<Act>) {
        let at = now(cx);
        let wanted: Vec<Wanted> = {
            let core = lock(&self.core);
            remind::wanted(&core.book, &core.rules, cx, at, self.offset)
        };
        let plan = remind::plan(&mut self.armed, wanted);
        let timer = cx.service::<TimerV1>();
        for id in plan.cancel {
            let timer = Arc::clone(&timer);
            cx.send(async move { timer.cancel(Default::default(), Cancel { id }).await.map(drop) });
        }
        for one in plan.set {
            let timer = Arc::clone(&timer);
            let request = At { id: one.id, at_ms: one.at, notice: one.notice };
            cx.send(async move { timer.at(Default::default(), request).await });
        }
    }

    pub(crate) fn auto_digest(&mut self, cx: &mut Cx<Act>) {
        if !cx.setting::<bool>("digestAuto") {
            return;
        }
        let (today, start) = {
            let core = lock(&self.core);
            (core.book.today.clone(), core.rules.day_start)
        };
        if self.digest.written == today || self.digest.tried == today {
            return;
        }
        let (hour, minute) = day::clock(&cx.setting::<String>("digestTime")).unwrap_or((22, 0));
        let Some(at) = day::instant(&today, hour, minute, start, self.offset) else {
            return;
        };
        if at <= now(cx) {
            self.digest.tried = today;
            cx.post(Act::Digest);
            return;
        }
        if self.digest.at != at {
            self.digest.at = at;
            let timer = cx.service::<TimerV1>();
            let request = At { id: DIGEST_TIMER.into(), at_ms: at, notice: None };
            cx.send(async move { timer.at(Default::default(), request).await });
        }
    }

    pub(crate) fn spinning(&mut self, cx: &mut Cx<Act>) {
        let rotating = {
            let core = lock(&self.core);
            cx.setting::<bool>("rotateTodos") && core.book.latest_started().is_none() && core.book.open_count() > 1
        };
        let seconds: u64 = cx.setting("todoRotationSeconds");
        let wanted = rotating.then(|| if seconds == 0 { 5 } else { seconds.clamp(1, 3_600) } * 1_000);
        if wanted == self.spinning {
            return;
        }
        self.spinning = wanted;
        let timer = cx.service::<TimerV1>();
        match wanted {
            Some(millis) => {
                cx.send(async move { timer.every(Default::default(), Every { id: SPIN_TIMER.into(), millis }).await });
            }
            None => cx.send(async move { timer.cancel(Default::default(), Cancel { id: SPIN_TIMER.into() }).await.map(drop) }),
        }
    }

    pub(crate) fn write(&mut self, cx: &mut Cx<Act>) {
        let Some(db) = self.db.filter(|_| !self.saving.busy) else {
            return;
        };
        let (mut change, today) = {
            let core = lock(&self.core);
            (self.saved.change(&core.book), core.book.today.clone())
        };
        if self.saving.waiting {
            let news = self.saving.unsaved != change.statements;
            self.saving.unsaved = std::mem::take(&mut change.statements);
            self.saved.put_back(change);
            if news {
                self.tell(cx, today);
            }
            return;
        }
        if self.saving.unsure {
            change.leave_out_mark();
        }
        if change.statements.is_empty() {
            return;
        }
        let first = !std::mem::replace(&mut self.saving.more, change.more);
        let last = !change.more;
        let statements = std::mem::take(&mut change.statements);
        self.saving.busy = true;
        cx.run(store::write(cx.service::<DbV1>(), db, statements), move |result| Act::Wrote(result, Some(change)));
        if first || last {
            self.tell(cx, today);
        }
    }

    fn tell(&mut self, cx: &mut Cx<Act>, today: String) {
        let sync = cx.service::<SyncDataV1>();
        let store = Offer { store: TODOS.to_owned() };
        cx.send(async move { sync.changed(Caller::default(), store).await.map(drop) });
        cx.publish(TodosV1::changed(), &Changed { date: today });
        self.index(cx);
    }

    pub(crate) fn wrote(&mut self, result: Result<(), Failure>, write: Option<store::Change>, cx: &mut Cx<Act>) {
        self.saving.busy = false;
        match result {
            Ok(()) => {
                self.saving.failures = 0;
                self.saving.unsaved = Vec::new();
                if self.screen.problem == Some("problem.write") {
                    self.screen.problem = None;
                }
                self.old.landed |= write.is_some_and(|write| write.marks_old());
            }
            Err(failure) => {
                eprintln!("the todos could not be written: {}", failure.code);
                if let Some(write) = write {
                    self.saved.put_back(write);
                }
                self.saving.failures = self.saving.failures.saturating_add(1);
                self.saving.waiting = true;
                self.screen.problem = Some("problem.write");
                let after = After { id: SAVE_TIMER.into(), millis: retry_after(self.saving.failures), notice: None };
                let timer = cx.service::<TimerV1>();
                cx.send(async move { timer.after(Default::default(), after).await });
            }
        }
        self.start_afresh(cx);
    }

    pub(crate) fn settle(&mut self, cx: &mut Cx<Act>, before: Option<&str>) {
        self.focusing(cx, before);
        self.write(cx);
        self.arm(cx);
        self.auto_digest(cx);
        self.spinning(cx);
        self.holidays(cx);
        bar::place(self, cx);
    }
}

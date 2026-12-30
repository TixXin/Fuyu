mod query;
mod revision;
mod search;
#[cfg(test)]
mod tests;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::Arc,
};

use app_kernel::Kernel;
use app_kit::form::{Form, FormAction, FormSearched, Request};
use gpui::{App, Context, Entity, SharedString, Subscription, Task, WeakEntity, Window, WindowId};

use self::query::{Observed, Query, Source, Wait};
pub(crate) use self::revision::Revision;
use crate::{Entry, spec};

type Read<V> = for<'a> fn(&'a mut V, &Window) -> Option<OptionForm<'a>>;
type Refresh<V> = fn(&mut V, &mut Window, &mut Context<V>);

pub struct OptionForm<'a> {
    form: &'a Entity<Form>,
    entry: &'a mut Entry,
    installed: bool,
}

impl<'a> OptionForm<'a> {
    pub fn new(form: &'a Entity<Form>, entries: &'a mut [Entry], plugin: &str) -> Option<Self> {
        let entry = entries.iter_mut().find(|entry| entry.plugin == plugin && !entry.values.failed)?;
        Some(Self { form, entry, installed: true })
    }

    pub(crate) fn installed(mut self, installed: bool) -> Self {
        self.installed = installed;
        self
    }
}

pub struct OptionLoad {
    state: Rc<State>,
    _heard: Vec<Subscription>,
}

struct State {
    owner: WindowId,
    form: WeakEntity<Form>,
    source: RefCell<Option<Rc<Source>>>,
    jobs: RefCell<HashMap<SharedString, Job>>,
    typing: RefCell<Option<search::Search>>,
    watches: revision::Watches,
    before_write: RefCell<Vec<Observed>>,
    check_write: Cell<bool>,
    writes: Cell<usize>,
    failed: Cell<bool>,
    closed: Cell<bool>,
}

struct Job {
    request: Request,
    deferred: bool,
    pending: Option<(Wait, Task<()>)>,
}

impl OptionLoad {
    pub fn subscribe<V: 'static>(
        form: &Entity<Form>, window: &mut Window, cx: &mut Context<V>, read: Read<V>, refresh: Refresh<V>,
    ) -> Self {
        let state = Rc::new(State {
            owner: window.window_handle().window_id(), form: form.downgrade(),
            source: RefCell::default(), jobs: RefCell::default(), typing: RefCell::default(),
            watches: revision::Watches::default(),
            before_write: RefCell::default(), check_write: Cell::new(false),
            writes: Cell::new(0), failed: Cell::new(false), closed: Cell::new(false),
        });
        let active = state.clone();
        let load = cx.subscribe_in(form, window, move |this, form, event: &FormAction, window, cx| {
            let FormAction::Load { key, request } = event else { return };
            let Some((plugin, field)) = parts(key) else { return };
            if active.closed.get() || active.owner != window.window_handle().window_id()
                || form.entity_id() != active.form.entity_id() || !form.read(cx).current(key, *request) {
                return;
            }
            let Some(now) = read(this, window).filter(|now| {
                now.form.entity_id() == form.entity_id() && now.entry.plugin == plugin
            }) else {
                active.watches.review(None);
                form.update(cx, |form, cx| form.retry(key, cx));
                return;
            };
            if !active.join(form, key, *request, cx) { return; }
            if !now.installed {
                active.watches.review(None);
                active.finish(key, cx);
                return;
            }
            if now.entry.suggests(field) {
                let name = spec::key(plugin, field);
                form.update(cx, |form, cx| {
                    form.suggests(name.clone(), cx);
                    form.set_matches(name, SharedString::default(), Vec::new(), cx);
                });
            }
            active.check_dependencies(now.entry);
            let Some(source) = active.ready() else {
                form.update(cx, |form, cx| form.finish_request(key, cx));
                return;
            };
            let Some(query) = Query::new(now.entry, field, &source) else {
                active.finish(key, cx);
                now.entry.values.results.insert(field.into(), false);
                refresh(this, window, cx);
                return;
            };
            let wait = query.start(&source, active.owner, cx);
            let answer = wait.answer();
            let (weak, name, ticket) = (Rc::downgrade(&active), key.clone(), *request);
            let task = cx.spawn_in(window, async move |this, cx| {
                let answer = answer.await;
                let Some(active) = weak.upgrade() else { return };
                let _ = this.update_in(cx, |this, window, cx| {
                    if !active.current(&name, ticket, &source, window, cx) { return; }
                    let Some(now) = read(this, window).filter(|now| now.form.entity_id() == active.form.entity_id()) else {
                        active.watches.review(None);
                        active.retry(false, cx);
                        return;
                    };
                    let changed = now.installed && query.receive(now.entry, &source, answer);
                    if !now.installed || changed {
                        active.watches.review(now.installed.then_some(&*now.entry));
                    }
                    active.finish(&name, cx);
                    if changed {
                        refresh(this, window, cx);
                    }
                });
            });
            if let Some(job) = active.jobs.borrow_mut().get_mut(key) {
                job.deferred = false;
                job.pending = Some((wait, task));
            }
        });
        let active = state.clone();
        let searched = cx.subscribe_in(form, window, move |this, _, event: &FormSearched, window, cx| {
            active.search(this, read, refresh, event, window, cx);
        });
        let watch = state.clone();
        let changed = cx.observe_in(&cx.entity(), window, move |this, _, window, cx| {
            watch.check_page(this, read, window, cx);
        });
        let watch = state.clone();
        let resized = cx.observe_window_bounds(window, move |this, window, cx| {
            watch.check_page(this, read, window, cx);
        });
        let watch = state.clone();
        let activation = cx.observe_window_activation(window, move |_, window, _| {
            if !window.is_window_active() { watch.typing.take(); }
        });
        let closing = state.clone();
        let closed = cx.on_window_closed(move |_, id| {
            if closing.owner == id { closing.close(); }
        });
        let closing = state.clone();
        let quit = cx.on_app_quit(move |_, _| {
            closing.close();
            async {}
        });
        Self { state, _heard: vec![load, searched, changed, resized, activation, closed, quit] }
    }

    pub fn window_id(&self) -> WindowId {
        self.state.owner
    }

    pub fn connect_kernel(&self, kernel: Arc<Kernel>, cx: &mut App) {
        if matches!(self.state.source.borrow().as_deref(), Some(Source::Kernel(old)) if Arc::ptr_eq(old, &kernel)) {
            return;
        }
        self.connect(Source::Kernel(kernel), cx);
    }

    fn connect(&self, source: Source, cx: &mut App) {
        if self.state.closed.get() { return; }
        self.cancel_removals();
        self.state.source.replace(Some(Rc::new(source)));
        self.state.forget_write();
        self.state.retry(false, cx);
    }

    pub fn writing(&self) {
        if self.state.writes.get() == 0 {
            self.state.check_write.set(false);
            let before = self.state.jobs.borrow().values().filter_map(|job| {
                job.pending.as_ref().map(|(wait, _)| wait.before_write())
            }).collect();
            self.state.before_write.replace(before);
        }
        self.state.writes.set(self.state.writes.get() + 1);
    }

    pub fn written(&self, saved: bool, cx: &mut App) {
        self.state.writes.set(self.state.writes.get() - 1);
        if saved {
            self.state.check_write.set(true);
        } else {
            self.state.failed.set(true);
            self.cancel_search();
            self.state.forget_write();
        }
        if self.state.ready().is_some() { self.state.retry(true, cx); }
    }

    pub fn reloaded(&self, cx: &mut App) {
        self.cancel_removals();
        self.state.failed.set(false);
        self.state.forget_write();
        self.state.retry(false, cx);
    }

    pub(crate) fn cancel_search(&self) {
        self.state.typing.take();
    }

    pub fn cancel(&self, cx: &mut App) {
        self.cancel_removals();
        self.state.forget_write();
        self.state.retry(false, cx);
    }
}

impl Drop for OptionLoad {
    fn drop(&mut self) {
        self.state.close();
    }
}

fn parts(key: &str) -> Option<(&str, &str)> {
    let (plugin, name) = spec::parts(key)?;
    Some((plugin, name.strip_prefix(spec::OPTIONS)?))
}

impl State {
    fn ready(&self) -> Option<Rc<Source>> {
        if self.writes.get() > 0 || self.failed.get() || self.closed.get() { return None; }
        self.source.borrow().clone()
    }

    fn join(self: &Rc<Self>, form: &Entity<Form>, key: &SharedString, request: Request, cx: &mut App) -> bool {
        if let Some(job) = self.jobs.borrow_mut().get_mut(key) {
            if job.request == request { return false; }
            self.leave_search(key);
            *job = Job { request, deferred: true, pending: None };
            return true;
        }
        let (active, name) = (Rc::downgrade(self), key.clone());
        let joined = form.update(cx, |form, _| form.on_leave(key, request, move || {
            if let Some(active) = active.upgrade() {
                active.leave_search(&name);
                active.jobs.borrow_mut().remove(&name);
            }
        }));
        if joined {
            self.jobs.borrow_mut().insert(key.clone(), Job { request, deferred: true, pending: None });
        }
        joined
    }

    fn current(&self, key: &SharedString, request: Request, source: &Rc<Source>, window: &Window, cx: &App) -> bool {
        !self.closed.get() && window.window_handle().window_id() == self.owner
            && self.source.borrow().as_ref().is_some_and(|now| Rc::ptr_eq(now, source))
            && self.jobs.borrow().get(key).is_some_and(|job| job.request == request && job.pending.is_some())
            && self.form.upgrade().is_some_and(|form| form.read(cx).current(key, request))
    }

    fn finish(&self, key: &SharedString, cx: &mut App) {
        if let Some(job) = self.jobs.borrow_mut().get_mut(key) {
            job.deferred = false;
            job.pending.take();
        }
        let _ = self.form.update(cx, |form, cx| form.finish_request(key, cx));
    }

    fn retry(&self, deferred_only: bool, cx: &mut App) {
        if !deferred_only { self.typing.take(); }
        let keys: Vec<_> = self.jobs.borrow().iter()
            .filter(|(_, job)| !deferred_only || job.deferred)
            .map(|(key, _)| key.clone()).collect();
        if keys.is_empty() { return; }
        let _ = self.form.update(cx, |form, cx| {
            for key in keys { form.retry(&key, cx); }
        });
    }

    fn forget_write(&self) {
        self.before_write.borrow_mut().clear();
        self.check_write.set(false);
    }

    fn check_dependencies(&self, entry: &mut Entry) {
        if self.check_write.replace(false) {
            self.before_write.borrow_mut().retain(|seen| seen.check_saved(entry) && self.writes.get() > 0);
        }
        let stale: Vec<_> = entry.values.queried.iter()
            .filter(|(key, old)| entry.query(key).as_ref() != Some(*old))
            .map(|(key, _)| key.clone()).collect();
        for key in stale {
            entry.values.queried.remove(&key);
            entry.values.results.remove(&key);
        }
    }

    fn check_page<V>(&self, this: &mut V, read: Read<V>, window: &Window, cx: &mut App) {
        if self.jobs.borrow().is_empty() && !self.check_write.get() && self.watches.is_empty() { return; }
        let Some(now) = read(this, window).filter(|now| now.form.entity_id() == self.form.entity_id()) else {
            self.watches.review(None);
            self.forget_write();
            self.retry(false, cx);
            return;
        };
        self.watches.review(now.installed.then_some(&*now.entry));
        if now.installed && self.check_write.get() { self.check_dependencies(now.entry); }
        self.check_search(&now, window, cx);
        if !self.jobs.borrow().keys().all(|key| parts(key).is_some_and(|(plugin, _)| plugin == now.entry.plugin)) {
            self.retry(false, cx);
        }
    }

    fn close(&self) {
        self.watches.review(None);
        self.closed.set(true);
        self.jobs.borrow_mut().clear();
        self.typing.take();
        self.forget_write();
        self.source.take();
    }
}

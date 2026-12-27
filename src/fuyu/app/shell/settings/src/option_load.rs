mod query;
#[cfg(test)]
mod tests;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use app_kernel::Kernel;
use app_kit::form::{Form, FormAction, Request};
use futures::future::{Either, select};
use fuyu_api::{BoxFuture, Failure, SettingsOptions, SettingsQuery};
use gpui::{App, AppContext, Context, Entity, SharedString, Subscription, Task, WeakEntity, Window, WindowId};

use self::query::{Query, Source};
use crate::{Entry, spec};

type Read<V> = for<'a> fn(&'a mut V, &Window) -> Option<OptionForm<'a>>;
type Refresh<V> = fn(&mut V, &mut Window, &mut Context<V>);

pub struct OptionForm<'a> {
    form: &'a Entity<Form>,
    entry: &'a mut Entry,
}

impl<'a> OptionForm<'a> {
    pub fn new(form: &'a Entity<Form>, entries: &'a mut [Entry], plugin: &str) -> Option<Self> {
        let entry = entries.iter_mut().find(|entry| entry.plugin == plugin && !entry.values.failed)?;
        Some(Self { form, entry })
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
    writes: Cell<usize>,
    failed: Cell<bool>,
    closed: Cell<bool>,
}

struct Job {
    request: Request,
    deferred: bool,
    task: Option<Task<()>>,
}

impl OptionLoad {
    pub fn subscribe<V: 'static>(
        form: &Entity<Form>, window: &mut Window, cx: &mut Context<V>, read: Read<V>, refresh: Refresh<V>,
    ) -> Self {
        let state = Rc::new(State {
            owner: window.window_handle().window_id(), form: form.downgrade(),
            source: RefCell::default(), jobs: RefCell::default(),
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
                form.update(cx, |form, cx| form.retry(key, cx));
                return;
            };
            if !active.join(form, key, *request, cx) { return; }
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
            let flight = query.start(&source, active.owner, cx);
            let (weak, name, ticket) = (Rc::downgrade(&active), key.clone(), *request);
            let task = cx.spawn_in(window, async move |this, cx| {
                let deadline = cx.background_executor().timer(Duration::from_secs(8));
                let answer = match select(flight.answer.clone(), Box::pin(deadline)).await {
                    Either::Left((answer, _)) => answer,
                    Either::Right(_) => Err(Failure::new(Failure::TIMEOUT, "settings.options")),
                };
                let Some(active) = weak.upgrade() else { return };
                let _ = this.update_in(cx, |this, window, cx| {
                    if !active.current(&name, ticket, &source, window, cx) { return; }
                    let Some(now) = read(this, window).filter(|now| now.form.entity_id() == active.form.entity_id()) else {
                        active.retry(false, cx);
                        return;
                    };
                    active.finish(&name, cx);
                    if query.receive(now.entry, &source, answer) {
                        refresh(this, window, cx);
                    }
                });
            });
            if let Some(job) = active.jobs.borrow_mut().get_mut(key) {
                job.deferred = false;
                job.task = Some(task);
            }
        });
        let watch = state.clone();
        let changed = cx.observe_in(&cx.entity(), window, move |this, _, window, cx| {
            watch.check_page(this, read, window, cx);
        });
        let watch = state.clone();
        let resized = cx.observe_window_bounds(window, move |this, window, cx| {
            watch.check_page(this, read, window, cx);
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
        Self { state, _heard: vec![load, changed, resized, closed, quit] }
    }

    pub fn window_id(&self) -> WindowId {
        self.state.owner
    }

    pub fn connect_kernel(&self, kernel: Arc<Kernel>, cx: &mut App) {
        self.connect(Some(kernel.clone()), move |plugin, query| kernel.settings_options(plugin, query), cx);
    }

    pub(crate) fn connect(
        &self, kernel: Option<Arc<Kernel>>,
        ask: impl Fn(String, SettingsQuery) -> BoxFuture<'static, Result<SettingsOptions, Failure>> + 'static,
        cx: &mut App,
    ) {
        if self.state.closed.get() { return; }
        if let Some(previous) = self.state.source.borrow().as_ref()
            && let (Some(old), Some(next)) = (&previous.kernel, &kernel)
            && Arc::ptr_eq(old, next) { return; }
        self.state.source.replace(Some(Rc::new(Source { kernel, ask: Box::new(ask) })));
        self.state.retry(false, cx);
    }

    pub fn writing(&self) {
        self.state.writes.set(self.state.writes.get() + 1);
    }

    pub fn written(&self, saved: bool, cx: &mut App) {
        self.state.writes.set(self.state.writes.get() - 1);
        if !saved { self.state.failed.set(true); }
        if self.state.ready().is_some() { self.state.retry(true, cx); }
    }

    pub fn reloaded(&self, cx: &mut App) {
        self.state.failed.set(false);
        self.state.retry(false, cx);
    }

    pub fn cancel(&self, cx: &mut App) {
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
            *job = Job { request, deferred: true, task: None };
            return true;
        }
        let (active, name) = (Rc::downgrade(self), key.clone());
        let joined = form.update(cx, |form, _| form.on_leave(key, request, move || {
            if let Some(active) = active.upgrade() { active.jobs.borrow_mut().remove(&name); }
        }));
        if joined {
            self.jobs.borrow_mut().insert(key.clone(), Job { request, deferred: true, task: None });
        }
        joined
    }

    fn current(&self, key: &SharedString, request: Request, source: &Rc<Source>, window: &Window, cx: &App) -> bool {
        !self.closed.get() && window.window_handle().window_id() == self.owner
            && self.source.borrow().as_ref().is_some_and(|now| Rc::ptr_eq(now, source))
            && self.jobs.borrow().get(key).is_some_and(|job| job.request == request)
            && self.form.upgrade().is_some_and(|form| form.read(cx).current(key, request))
    }

    fn finish(&self, key: &SharedString, cx: &mut App) {
        if let Some(job) = self.jobs.borrow_mut().get_mut(key) {
            job.deferred = false;
            job.task.take();
        }
        let _ = self.form.update(cx, |form, cx| form.finish_request(key, cx));
    }

    fn retry(&self, deferred_only: bool, cx: &mut App) {
        let keys: Vec<_> = self.jobs.borrow().iter()
            .filter(|(_, job)| !deferred_only || job.deferred)
            .map(|(key, _)| key.clone()).collect();
        if keys.is_empty() { return; }
        let _ = self.form.update(cx, |form, cx| {
            for key in keys { form.retry(&key, cx); }
        });
    }

    fn check_page<V>(&self, this: &mut V, read: Read<V>, window: &Window, cx: &mut App) {
        if self.jobs.borrow().is_empty() { return; }
        if !read(this, window).is_some_and(|now| {
            now.form.entity_id() == self.form.entity_id()
                && self.jobs.borrow().keys().all(|key| parts(key).is_some_and(|(plugin, _)| plugin == now.entry.plugin))
        }) {
            self.retry(false, cx);
        }
    }

    fn close(&self) {
        self.closed.set(true);
        self.jobs.borrow_mut().clear();
        self.source.take();
    }
}

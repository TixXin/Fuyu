use std::{
    cell::RefCell,
    collections::HashSet,
    rc::{Rc, Weak},
    sync::Arc,
    time::{Duration, Instant},
};

use app_kernel::{Kernel, Status};
use futures::{FutureExt, future::{AbortHandle, Abortable, Either, Shared, select}};
use fuyu_api::{BoxFuture, Failure, Manifest, Setting, SettingKind, SettingsOptions, SettingsQuery};
use serde_json::Value;
use gpui::{App, AppContext, Global, Task, WindowId};

use crate::Entry;

pub(super) type Answer = Result<SettingsOptions, Failure>;

pub(super) enum Source {
    Kernel(Arc<Kernel>),
    #[cfg(test)]
    Custom(Box<dyn Fn(String, SettingsQuery) -> BoxFuture<'static, Answer>>),
}

impl Source {
    fn ask(&self, query: &Query) -> BoxFuture<'static, Answer> {
        match self {
            Self::Kernel(kernel) => match &query.manifest {
                Some(manifest) => kernel.load_settings_options(Arc::clone(manifest), query.query.clone()),
                None => Box::pin(async { Err(Failure::new(Failure::PEER_GONE, "missing settings owner")) }),
            },
            #[cfg(test)]
            Self::Custom(ask) => ask(query.plugin.clone(), query.query.clone()),
        }
    }
}

pub(super) struct Query {
    plugin: String,
    read_at: Option<Instant>,
    version: String,
    manifest: Option<Arc<Manifest>>,
    query: SettingsQuery,
    was_ready: bool,
}

fn installed(kernel: &Kernel, entry: &Entry) -> Option<Arc<Manifest>> {
    let owner = entry.values.read_owner.upgrade()?;
    let plugin = kernel.plugins().into_iter().find(|plugin| plugin.id.as_ref() == entry.plugin)?;
    if !matches!(plugin.status, Status::Running | Status::Idle | Status::Starting)
        || plugin.version != entry.values.version || owner.id != entry.plugin || owner.version != plugin.version
        || !Arc::ptr_eq(&owner, plugin.manifest.as_ref()?) {
        return None;
    }
    Some(owner)
}

fn declared(manifest: &Manifest, entry: &Entry, query: &SettingsQuery) -> bool {
    std::iter::once(&query.key).chain(query.values.keys()).all(|key| {
        let Some(field) = entry.settings.iter().find(|s| s.key == *key) else { return false };
        let Some(current) = manifest.settings.iter().find(|s| s.key == *key) else { return false };
        field.kind == current.kind && field.extra == current.extra && field.default == current.default
            && field.systems == current.systems && field.min == current.min && field.max == current.max
            && (current.extra.contains_key("options_from") || field.options == current.options)
    })
}

impl Query {
    fn checked(entry: &Entry, field: &str) -> Option<SettingsQuery> {
        let query = entry.query(field)?;
        let setting = entry.settings.iter().find(|s| s.key == field)?;
        if !crate::spec::shown(setting) || !setting.condition_problems(&entry.settings).is_empty()
            || !query.values.iter().all(|(key, value)| entry.settings.iter().any(|s| {
                s.key == *key && !matches!(s.kind, SettingKind::Password | SettingKind::Unknown)
                    && !s.extra.contains_key("secret_id")
                    && (s.accepts(value) || value.is_null() && s.default.is_null())
            })) {
            return None;
        }
        Some(query)
    }

    pub fn new(entry: &Entry, field: &str, source: &Source) -> Option<Self> {
        let query = Self::checked(entry, field)?;
        let manifest = match source {
            Source::Kernel(kernel) => Some(installed(kernel, entry).filter(|m| declared(m, entry, &query))?),
            #[cfg(test)]
            Source::Custom(_) => None,
        };
        Some(Self {
            plugin: entry.plugin.clone(), read_at: entry.values.read_at,
            version: entry.values.version.clone(), was_ready: entry.values.queried.get(field) == Some(&query),
            manifest, query,
        })
    }

    pub fn typed(mut self, text: String) -> Self {
        self.query.query = text;
        self
    }

    fn same_place(&self, entry: &Entry, source: &Source) -> bool {
        if entry.plugin != self.plugin || entry.values.read_at != self.read_at || entry.values.version != self.version {
            return false;
        }
        match (source, &self.manifest) {
            (Source::Kernel(kernel), Some(was)) => installed(kernel, entry).is_some_and(|now| Arc::ptr_eq(&now, was)),
            #[cfg(test)]
            (Source::Custom(_), None) => true,
            _ => false,
        }
    }

    pub fn can_suggest(&self, entry: &Entry, source: &Source) -> bool {
        let key = &self.query.key;
        if !self.was_ready || !self.same_place(entry, source) || !entry.suggests(key)
            || entry.values.results.get(key) == Some(&false) { return false; }
        let Some(base) = Self::checked(entry, key) else { return false };
        let Some(field) = entry.settings.iter().find(|s| s.key == *key) else { return false };
        let now = |s: &Setting| entry.now(s).clone();
        base.options_from == self.query.options_from && base.values == self.query.values
            && entry.values.queried.get(key) == Some(&base)
            && self.manifest.as_ref().is_none_or(|m| declared(m, entry, &base))
            && fuyu_api::is_wanted(&entry.settings, key, &now)
            && field.disabled_if().is_ok_and(|tests| tests.is_empty() || !fuyu_api::conditions_hold(&entry.settings, &tests, &now))
    }

    pub fn suggest(&self, entry: &Entry, source: &Source, answer: Answer) -> Option<(String, Vec<Value>)> {
        if !self.can_suggest(entry, source) { return None; }
        let options = answer.ok()?;
        (options.key == self.query.key && Setting::check_options(&options.items).is_ok())
            .then_some((options.key, options.items))
    }

    pub fn receive(self, entry: &mut Entry, source: &Source, answer: Answer) -> bool {
        if !self.same_place(entry, source) || entry.query(&self.query.key).as_ref() != Some(&self.query)
            || self.was_ready != (entry.values.queried.get(&self.query.key) == Some(&self.query)) {
            return false;
        }
        let key = self.query.key.clone();
        if answer.as_ref().is_err_and(|why| why.is(Failure::CANCELLED)) {
            entry.values.queried.remove(&key);
        }
        let ok = answer.is_ok_and(|options| entry.receive_options(self.query, options));
        entry.values.results.insert(key, ok);
        true
    }

    pub fn start(&self, source: &Source, window: WindowId, cx: &mut App) -> Wait {
        if let Some(manifest) = &self.manifest {
            let flights = cx.default_global::<Flights>();
            flights.0.retain(|weak| weak.strong_count() != 0);
            for flight in flights.0.iter().rev().filter_map(Weak::upgrade) {
                if flight.manifest.as_ref().is_some_and(|other| Arc::ptr_eq(manifest, other))
                    && flight.query == self.query && flight.pending() && flight.windows.borrow_mut().insert(window) {
                    return Wait { flight, window, read_at: self.read_at };
                }
            }
        }
        let ask = source.ask(self);
        let deadline = cx.background_executor().timer(Duration::from_secs(8));
        let (cancel, cancelled) = AbortHandle::new_pair();
        let answer = cx.background_spawn(async move {
            match select(deadline, Abortable::new(ask, cancelled)).await {
                Either::Left(_) => Err(Failure::new(Failure::TIMEOUT, "settings.options")),
                Either::Right((Ok(answer), _)) => answer,
                Either::Right((Err(_), _)) => Err(Failure::new(Failure::CANCELLED, "settings.options")),
            }
        }).shared();
        let flight = Rc::new(Flight {
            manifest: self.manifest.clone(), query: self.query.clone(),
            windows: RefCell::new(HashSet::from([window])), answer, cancel,
        });
        if self.manifest.is_some() {
            cx.default_global::<Flights>().0.push(Rc::downgrade(&flight));
        }
        Wait { flight, window, read_at: self.read_at }
    }
}

pub(super) struct Wait {
    flight: Rc<Flight>,
    window: WindowId,
    read_at: Option<Instant>,
}

impl Wait {
    pub fn answer(&self) -> impl Future<Output = Answer> + use<> {
        let answer = self.flight.answer.clone();
        let cancel = self.flight.cancel.clone();
        async move {
            let answer = answer.await;
            if cancel.is_aborted() {
                return Err(Failure::new(Failure::CANCELLED, "settings.options"));
            }
            answer
        }
    }

    pub fn before_write(&self) -> Observed {
        Observed { flight: Rc::downgrade(&self.flight), read_at: self.read_at }
    }
}

impl Drop for Wait {
    fn drop(&mut self) {
        self.flight.windows.borrow_mut().remove(&self.window);
    }
}

pub(super) struct Observed {
    flight: Weak<Flight>,
    read_at: Option<Instant>,
}

impl Observed {
    pub fn check_saved(&self, entry: &Entry) -> bool {
        let Some(flight) = self.flight.upgrade() else { return false };
        let Some(owner) = entry.values.read_owner.upgrade() else { return false };
        if self.read_at != entry.values.read_at || owner.id != entry.plugin || owner.version != entry.values.version
            || !flight.manifest.as_ref().is_some_and(|m| Arc::ptr_eq(m, &owner)) {
            return false;
        }
        if entry.query(&flight.query.key).is_some_and(|now| now != flight.query) {
            flight.cancel.abort();
            return false;
        }
        true
    }
}

struct Flight {
    manifest: Option<Arc<Manifest>>,
    query: SettingsQuery,
    windows: RefCell<HashSet<WindowId>>,
    answer: Shared<Task<Answer>>,
    cancel: AbortHandle,
}

impl Flight {
    fn pending(&self) -> bool {
        !self.cancel.is_aborted() && self.answer.clone().now_or_never().is_none()
    }
}

impl Drop for Flight {
    fn drop(&mut self) {
        self.cancel.abort();
    }
}

#[derive(Default)]
struct Flights(Vec<Weak<Flight>>);

impl Global for Flights {}

#[cfg(test)]
mod tests {
    use app_kit::{Spec, Theme, form::{Form, FormSpec}, install};
    use futures::channel::oneshot;
    use gpui::TestAppContext;
    use serde_json::json;

    use super::*;
    use crate::tests::words;

    fn window(cx: &mut TestAppContext) -> WindowId {
        let (_, cx) = cx.add_window_view(|_, cx| Form::new(FormSpec::default(), cx));
        cx.update(|window, _| window.window_handle().window_id())
    }

    type Pending = Rc<RefCell<Vec<oneshot::Sender<Answer>>>>;

    fn example() -> (Query, Source, Pending) {
        let title = words("屏幕", "Screen");
        let manifest = Manifest::new("example".into(), "1.0.0".into(), "MIT".into(), title.clone(), title, "screen".into());
        let query = Query {
            plugin: manifest.id.clone(), version: manifest.version.clone(), read_at: None, was_ready: false,
            manifest: Some(Arc::new(manifest)),
            query: SettingsQuery {
                key: "layout".into(), options_from: "layouts".into(),
                values: [("screen".into(), json!("left"))].into(),
                query: String::new(),
            },
        };
        let pending = Rc::new(RefCell::new(Vec::new()));
        let sent = pending.clone();
        let source = Source::Custom(Box::new(move |_, _| {
            let (send, answer) = oneshot::channel();
            sent.borrow_mut().push(send);
            Box::pin(async move { answer.await.unwrap() })
        }));
        (query, source, pending)
    }

    #[gpui::test]
    fn two_windows_share_a_pending_query_until_both_leave_but_never_across_packages(cx: &mut TestAppContext) {
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let (first, second) = (window(cx), window(cx));
        let (mut query, source, pending) = example();
        let a = cx.update(|cx| query.start(&source, first, cx));
        let b = cx.update(|cx| query.start(&source, second, cx));
        assert_eq!(pending.borrow().len(), 1);
        drop(a);
        cx.run_until_parked();
        assert!(!pending.borrow()[0].is_canceled());
        let rejoined = cx.update(|cx| query.start(&source, first, cx));
        assert_eq!(pending.borrow().len(), 1);
        drop(rejoined);
        query.manifest = Some(Arc::new(query.manifest.as_deref().unwrap().clone()));
        let replacement = cx.update(|cx| query.start(&source, first, cx));
        assert_eq!(pending.borrow().len(), 2);
        drop(b);
        cx.run_until_parked();
        assert!(pending.borrow()[0].is_canceled());
        assert!(!pending.borrow()[1].is_canceled());
        drop(replacement);
        cx.run_until_parked();
        assert!(pending.borrow()[1].is_canceled());
    }

    #[gpui::test]
    fn only_identical_unfinished_queries_can_be_joined(cx: &mut TestAppContext) {
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let (first, second) = (window(cx), window(cx));
        let (mut query, source, pending) = example();
        let a = cx.update(|cx| query.start(&source, first, cx));
        query.query.options_from = "other".into();
        let other = cx.update(|cx| query.start(&source, second, cx));
        query.query.options_from = "layouts".into();
        query.query.values.insert("screen".into(), json!("right"));
        let stale = cx.update(|cx| query.start(&source, second, cx));
        query.query.values.insert("screen".into(), json!("left"));
        let b = cx.update(|cx| query.start(&source, second, cx));
        assert_eq!(pending.borrow().len(), 3);
        drop((other, stale, b));
        let result = Ok(SettingsOptions { key: "layout".into(), items: vec![json!("wide")] });
        pending.borrow_mut().remove(0).send(result.clone()).unwrap();
        cx.run_until_parked();
        let refresh = cx.update(|cx| query.start(&source, second, cx));
        assert_eq!(pending.borrow().len(), 3);
        assert_eq!(a.answer().now_or_never(), Some(result));
        drop(a);
        let cancelled = Err(Failure::new(Failure::CANCELLED, "settings.options"));
        pending.borrow_mut().pop().unwrap().send(cancelled.clone()).unwrap();
        cx.run_until_parked();
        let retry = cx.update(|cx| query.start(&source, first, cx));
        assert_eq!(pending.borrow().len(), 3);
        assert_eq!(refresh.answer().now_or_never(), Some(cancelled));
        assert!(retry.answer().now_or_never().is_none());
    }
}

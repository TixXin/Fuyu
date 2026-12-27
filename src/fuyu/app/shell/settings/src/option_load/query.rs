use std::{
    cell::RefCell,
    collections::HashSet,
    rc::{Rc, Weak},
    sync::Arc,
    time::Instant,
};

use app_kernel::{Kernel, Status};
use futures::{FutureExt, future::Shared};
use fuyu_api::{BoxFuture, Failure, Manifest, SettingKind, SettingsOptions, SettingsQuery};
use gpui::{App, AppContext, Global, Task, WindowId};

use crate::Entry;

pub(super) type Answer = Result<SettingsOptions, Failure>;
pub(super) type Ask = dyn Fn(String, SettingsQuery) -> BoxFuture<'static, Answer>;

pub(super) struct Source {
    pub kernel: Option<Arc<Kernel>>,
    pub ask: Box<Ask>,
}

pub(super) struct Query {
    plugin: String,
    read_at: Option<Instant>,
    version: String,
    manifest: Option<Arc<Manifest>>,
    query: SettingsQuery,
}

fn installed(kernel: &Kernel, entry: &Entry) -> Option<Arc<Manifest>> {
    let plugin = kernel.plugins().into_iter().find(|plugin| plugin.id.as_ref() == entry.plugin)?;
    if !matches!(plugin.status, Status::Running | Status::Idle | Status::Starting)
        || plugin.version != entry.values.version {
        return None;
    }
    plugin.manifest.filter(|m| m.id == entry.plugin && m.version == plugin.version)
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
    pub fn new(entry: &Entry, field: &str, source: &Source) -> Option<Self> {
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
        let manifest = match &source.kernel {
            Some(kernel) => Some(installed(kernel, entry).filter(|m| declared(m, entry, &query))?),
            None => None,
        };
        Some(Self {
            plugin: entry.plugin.clone(), read_at: entry.values.read_at,
            version: entry.values.version.clone(), manifest, query,
        })
    }

    pub fn receive(self, entry: &mut Entry, source: &Source, answer: Answer) -> bool {
        if entry.plugin != self.plugin || entry.values.read_at != self.read_at || entry.values.version != self.version
            || entry.query(&self.query.key).as_ref() != Some(&self.query)
            || answer.as_ref().is_err_and(|why| why.is(Failure::CANCELLED)) {
            return false;
        }
        match (&source.kernel, &self.manifest) {
            (Some(kernel), Some(was)) if installed(kernel, entry).is_some_and(|now| Arc::ptr_eq(&now, was)) => {}
            (None, None) => {}
            _ => return false,
        }
        let key = self.query.key.clone();
        let ok = answer.is_ok_and(|options| entry.receive_options(self.query, options));
        entry.values.results.insert(key, ok);
        true
    }

    pub fn start(&self, source: &Source, window: WindowId, cx: &mut App) -> Rc<Flight> {
        let send = || (source.ask)(self.plugin.clone(), self.query.clone());
        if let Some(manifest) = &self.manifest {
            let flights = cx.default_global::<Flights>();
            let same_field = |flight: &Flight| flight.query.key == self.query.key
                && flight.manifest.as_ref().is_some_and(|other| Arc::ptr_eq(manifest, other));
            if let Some(flight) = flights.0.iter().filter_map(Weak::upgrade).find(|flight| same_field(flight))
                && flight.join(&self.query, window) {
                return flight;
            }
            flights.0.retain(|weak| weak.upgrade().is_some_and(|flight| !same_field(&flight)));
        }
        let flight = Rc::new(Flight {
            manifest: self.manifest.clone(), query: self.query.clone(),
            windows: RefCell::new(HashSet::from([window])),
            answer: cx.background_spawn(send()).shared(),
        });
        if self.manifest.is_some() {
            cx.default_global::<Flights>().0.push(Rc::downgrade(&flight));
        }
        flight
    }
}

pub(super) struct Flight {
    manifest: Option<Arc<Manifest>>,
    query: SettingsQuery,
    windows: RefCell<HashSet<WindowId>>,
    pub answer: Shared<Task<Answer>>,
}

impl Flight {
    fn join(&self, query: &SettingsQuery, window: WindowId) -> bool {
        self.query == *query && self.answer.peek().is_none() && self.windows.borrow_mut().insert(window)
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

    #[gpui::test]
    fn two_windows_share_a_pending_query_until_both_leave_but_never_across_packages(cx: &mut TestAppContext) {
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let (first, second) = (window(cx), window(cx));
        let title = words("屏幕", "Screen");
        let manifest = Manifest::new("example".into(), "1.0.0".into(), "MIT".into(), title.clone(), title, "screen".into());
        let mut query = Query {
            plugin: manifest.id.clone(), version: manifest.version.clone(), read_at: None,
            manifest: Some(Arc::new(manifest.clone())),
            query: SettingsQuery {
                key: "layout".into(), options_from: "layouts".into(),
                values: [("screen".into(), json!("left"))].into(),
            },
        };
        let pending = Rc::new(RefCell::new(Vec::new()));
        let sent = pending.clone();
        let source = Source { kernel: None, ask: Box::new(move |_, _| {
            let (send, answer) = oneshot::channel();
            sent.borrow_mut().push(send);
            Box::pin(async move { answer.await.unwrap() })
        }) };
        let a = cx.update(|cx| query.start(&source, first, cx));
        let b = cx.update(|cx| query.start(&source, second, cx));
        assert_eq!(pending.borrow().len(), 1);
        drop(a);
        cx.run_until_parked();
        assert!(!pending.borrow()[0].is_canceled());
        query.manifest = Some(Arc::new(manifest));
        let replacement = cx.update(|cx| query.start(&source, first, cx));
        assert_eq!(pending.borrow().len(), 2);
        drop(b);
        cx.run_until_parked();
        assert!(pending.borrow()[0].is_canceled());
        assert!(!pending.borrow()[1].is_canceled());
        drop(replacement);
    }
}

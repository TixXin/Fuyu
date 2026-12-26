use std::{
    collections::HashMap,
    marker::PhantomData,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use fuyu_api::{
    BoxFuture, Caller, Contract, Failure, Out, Parts, Signal, SignalKind, Wire, decode,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{
    ahead::{Held, Listener},
    caught::words,
    kernel::Kernel,
    lock,
    shared::Shared,
};

type Source = Arc<
    dyn Fn(Caller, &[u8], Parts) -> Result<BoxFuture<'static, Result<(), Failure>>, Failure>
        + Send
        + Sync,
>;
type ServicesChanged = Arc<dyn Fn(&[String]) + Send + Sync>;
type Heard = Arc<dyn Fn() + Send + Sync>;
type PerPlugin = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;
pub(crate) type Steps = Vec<Step>;

pub(crate) struct Step {
    name: String,
    run: PerPlugin,
    task: Option<tokio::task::JoinHandle<Result<(), String>>>,
    best_effort: bool,
}

type Undoes = Arc<dyn Fn(&str, &str, &Value) -> Result<(), String> + Send + Sync>;

#[derive(Clone)]
pub(crate) struct Sourced {
    pub kind: SignalKind,
    pub own: bool,
    pub by_user: bool,
    pub start: Source,
}

#[derive(Default)]
struct Module {
    name: String,
    release: Option<PerPlugin>,
    run_ended: Vec<PerPlugin>,
    close_files: Vec<PerPlugin>,
    forget: Vec<PerPlugin>,
    undoes: Option<Undoes>,
    holders_changed: Vec<Heard>,
    services_changed: Vec<ServicesChanged>,
}

#[derive(PartialEq, Eq)]
pub(crate) enum Cleanup {
    Run,
    Files,
    Forget,
}

#[derive(Default)]
pub(crate) struct Systems {
    pending: HashMap<Arc<str>, (Cleanup, Steps)>,
    pub wires: HashMap<&'static str, Arc<dyn Wire>>,
    pub sources: HashMap<(&'static str, &'static str), Sourced>,
    pub listeners: HashMap<&'static str, Listener>,
    modules: Vec<Module>,
}

impl Systems {
    pub fn of(
        name: &str,
        release: PerPlugin,
        start: impl FnOnce(&mut Ctx) -> Result<(), String>,
    ) -> Result<Self, String> {
        let mut ctx = Ctx::default();
        let started = catch_unwind(AssertUnwindSafe(|| start(&mut ctx)))
            .unwrap_or_else(|panic| Err(words(&*panic)));
        started.map_err(|error| format!("{name}: {error}"))?;
        let module = Module {
            name: name.to_owned(),
            release: Some(release),
            run_ended: ctx.run_ended,
            close_files: ctx.close_files,
            forget: ctx.forget,
            undoes: ctx.undoes,
            holders_changed: ctx.holders_changed,
            services_changed: ctx.services_changed,
        };
        Ok(Self {
            wires: ctx.wires,
            sources: ctx.sources,
            listeners: ctx.listeners,
            modules: vec![module],
            pending: HashMap::new(),
        })
    }

    pub fn join(&mut self, other: Self) -> Result<(), String> {
        if let Some(taken) = other
            .wires
            .keys()
            .find(|service| self.wires.contains_key(*service))
        {
            return Err(format!("{taken} is already there"));
        }
        self.wires.extend(other.wires);
        self.sources.extend(other.sources);
        self.listeners.extend(other.listeners);
        self.modules.extend(other.modules);
        Ok(())
    }

    pub fn releases(&self) -> Steps {
        self.each(|module| module.release.as_slice())
    }

    pub fn pending(&self, id: &str) -> bool {
        self.pending.contains_key(id)
    }

    pub fn forgetting(&self, id: &str) -> bool {
        matches!(self.pending.get(id), Some((Cleanup::Forget, _)))
    }

    pub fn holders_changed(&self) -> Vec<Heard> {
        let modules = self.modules.iter();
        let all = modules.flat_map(|module| module.holders_changed.iter().cloned());
        all.collect()
    }

    pub fn undoes(&self, name: &str) -> Option<Undoes> {
        let module = self.modules.iter().find(|module| module.name == name)?;
        module.undoes.clone()
    }

    fn each(&self, steps: impl Fn(&Module) -> &[PerPlugin]) -> Steps {
        let mut all = Vec::new();
        for module in self.modules.iter().rev() {
            for step in steps(module).iter().rev() {
                all.push(Step {
                    name: module.name.clone(),
                    run: Arc::clone(step),
                    task: None,
                    best_effort: false,
                });
            }
        }
        all
    }
}

impl Kernel {
    pub fn system_with_result(
        &self,
        name: &str,
        release: impl Fn(&str) -> Result<(), String> + Send + Sync + 'static,
        start: impl FnOnce(&mut Ctx) -> Result<(), String>,
    ) -> Result<(), String> {
        let module = Systems::of(name, Arc::new(release), start)?;
        let names: Vec<_> = module.wires.keys().map(|key| (*key).to_owned()).collect();
        lock(&self.0.systems).join(module)?;
        self.0.services_changed(&names);
        Ok(())
    }
}

impl Shared {
    pub(crate) fn services_changed(&self, names: &[String]) {
        if names.is_empty() {
            return;
        }
        let listeners: Vec<_> = lock(&self.systems).modules.iter()
            .flat_map(|module| module.services_changed.iter().cloned()).collect();
        for listener in listeners {
            listener(names);
        }
    }

    pub async fn finish_cleanup(&self, id: &Arc<str>) -> Result<Option<Cleanup>, String> {
        let pending = lock(&self.systems).pending.remove(id);
        let Some((kind, steps)) = pending else { return Ok(None) };
        self.finish_steps(id, kind, steps).await.map(Some)
    }

    async fn finish_steps(&self, id: &Arc<str>, kind: Cleanup, mut steps: Steps) -> Result<Cleanup, String> {
        if let Err(error) = self.clean(id, &mut steps).await {
            lock(&self.systems).pending.insert(Arc::clone(id), (kind, steps));
            return Err(error);
        }
        Ok(kind)
    }

    pub async fn run_ended(&self, id: &Arc<str>) {
        let steps = lock(&self.systems).each(|module| &module.run_ended);
        let _ = self.finish_steps(id, Cleanup::Run, steps).await;
    }

    pub async fn close_files(&self, id: &Arc<str>) -> Result<(), String> {
        if self.finish_cleanup(id).await? == Some(Cleanup::Files) {
            return Ok(());
        }
        let steps = lock(&self.systems).each(|module| &module.close_files);
        self.finish_steps(id, Cleanup::Files, steps).await.map(drop)
    }

    pub async fn forget_elsewhere(&self, id: &Arc<str>) -> Result<(), String> {
        let mut steps = lock(&self.systems).each(|module| &module.forget);
        for step in &mut steps {
            step.best_effort = true;
        }
        self.finish_steps(id, Cleanup::Forget, steps).await.map(drop)
    }

    pub async fn clean(&self, id: &Arc<str>, steps: &mut Steps) -> Result<(), String> {
        let mut errors = Vec::new();
        for mut step in std::mem::take(steps) {
            let mut task = step.task.take().unwrap_or_else(|| {
                let plugin = Arc::clone(id);
                let run = Arc::clone(&step.run);
                tokio::task::spawn_blocking(move || run(&plugin))
            });
            let error = match tokio::time::timeout(self.limits.stop, &mut task).await {
                Ok(Ok(Ok(()))) => continue,
                Ok(Ok(Err(error))) if step.best_effort => {
                    self.trouble(Some(id), format!("{}: {error}", step.name));
                    continue;
                }
                Ok(Ok(Err(error))) => error,
                Ok(Err(error)) if error.is_panic() => words(&*error.into_panic()),
                Ok(Err(error)) => error.to_string(),
                Err(_) => {
                    step.task = Some(task);
                    "cleanup timed out".to_owned()
                }
            };
            let detail = format!("{}: {error}", step.name);
            step.best_effort = false;
            steps.push(step);
            self.trouble(Some(id), &detail);
            errors.push(detail);
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }
}

#[derive(Default)]
pub struct Ctx {
    wires: HashMap<&'static str, Arc<dyn Wire>>,
    sources: HashMap<(&'static str, &'static str), Sourced>,
    listeners: HashMap<&'static str, Listener>,
    run_ended: Vec<PerPlugin>,
    close_files: Vec<PerPlugin>,
    forget: Vec<PerPlugin>,
    undoes: Option<Undoes>,
    holders_changed: Vec<Heard>,
    services_changed: Vec<ServicesChanged>,
}

impl Ctx {
    pub fn provide<C: Contract>(&mut self, api: Arc<C::Api>) -> Provided<'_, C> {
        self.wires.insert(C::NAME, C::serve(api));
        Provided {
            ctx: self,
            last: None,
            contract: PhantomData,
        }
    }

    pub fn run_ended(&mut self, end: impl Fn(&str) + Send + Sync + 'static) {
        self.run_ended.push(Arc::new(move |plugin| {
            end(plugin);
            Ok(())
        }));
    }

    pub fn close_files(&mut self, close: impl Fn(&str) + Send + Sync + 'static) {
        self.close_files.push(Arc::new(move |plugin| {
            close(plugin);
            Ok(())
        }));
    }

    pub fn listens<G: Send + 'static>(
        &mut self,
        name: &'static str,
        listen: impl Fn() -> Result<G, String> + Send + Sync + 'static,
    ) {
        let listen = move || listen().map(|held| Box::new(held) as Held);
        self.listeners.insert(name, Arc::new(listen));
    }

    pub fn forget(&mut self, forget: impl Fn(&str) -> Result<(), String> + Send + Sync + 'static) {
        self.forget.push(Arc::new(forget));
    }

    pub fn services_changed(&mut self, hear: impl Fn(&[String]) + Send + Sync + 'static) {
        self.services_changed.push(Arc::new(hear));
    }

    pub fn holders_changed(&mut self, hear: impl Fn() + Send + Sync + 'static) {
        self.holders_changed.push(Arc::new(hear));
    }

    pub fn undoes(
        &mut self,
        undoes: impl Fn(&str, &str, &Value) -> Result<(), String> + Send + Sync + 'static,
    ) {
        self.undoes = Some(Arc::new(undoes));
    }
}

pub struct Provided<'a, C> {
    ctx: &'a mut Ctx,
    last: Option<&'static str>,
    contract: PhantomData<C>,
}

impl<C: Contract> Provided<'_, C> {
    pub fn state<P, T, F>(self, signal: Signal<P, T>, source: F) -> Self
    where
        P: DeserializeOwned + 'static,
        T: Serialize + 'static,
        F: Fn(Caller, P, Out<T>) -> BoxFuture<'static, Result<(), Failure>> + Send + Sync + 'static,
    {
        self.add(signal, false, source)
    }

    pub fn event<P, T, F>(self, signal: Signal<P, T>, source: F) -> Self
    where
        P: DeserializeOwned + 'static,
        T: Serialize + 'static,
        F: Fn(Caller, P, Out<T>) -> BoxFuture<'static, Result<(), Failure>> + Send + Sync + 'static,
    {
        self.add(signal, false, source)
    }

    pub fn own<P, T, F>(self, signal: Signal<P, T>, source: F) -> Self
    where
        P: DeserializeOwned + 'static,
        T: Serialize + 'static,
        F: Fn(Caller, P, Out<T>) -> BoxFuture<'static, Result<(), Failure>> + Send + Sync + 'static,
    {
        self.add(signal, true, source)
    }

    pub fn by_user(self) -> Self {
        let last = self.last.map(|name| (C::NAME, name));
        if let Some(sourced) = last.and_then(|key| self.ctx.sources.get_mut(&key)) {
            sourced.by_user = true;
        }
        self
    }

    fn add<P, T, F>(mut self, signal: Signal<P, T>, own: bool, source: F) -> Self
    where
        P: DeserializeOwned + 'static,
        T: Serialize + 'static,
        F: Fn(Caller, P, Out<T>) -> BoxFuture<'static, Result<(), Failure>> + Send + Sync + 'static,
    {
        let start: Source = Arc::new(move |caller, param, parts| {
            Ok(source(caller, decode(param)?, Out::new(parts)))
        });
        self.ctx.sources.insert(
            (C::NAME, signal.name),
            Sourced {
                kind: signal.kind,
                own,
                by_user: false,
                start,
            },
        );
        self.last = Some(signal.name);
        self
    }
}

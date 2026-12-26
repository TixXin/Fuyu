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
pub(crate) type Steps = Vec<(String, PerPlugin)>;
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

#[derive(Default)]
pub(crate) struct Systems {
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

    pub fn run_ended(&self) -> Steps {
        self.each(|module| &module.run_ended)
    }

    pub fn close_files(&self) -> Steps {
        self.each(|module| &module.close_files)
    }

    pub fn forgets(&self) -> Steps {
        self.each(|module| &module.forget)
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
                all.push((module.name.clone(), Arc::clone(step)));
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

    pub async fn clean(&self, id: &Arc<str>, steps: &mut Steps) -> Result<(), String> {
        let mut errors = Vec::new();
        for (name, step) in std::mem::take(steps) {
            let plugin = Arc::clone(id);
            let run = Arc::clone(&step);
            let mut task = tokio::task::spawn_blocking(move || run(&plugin));
            let error = match tokio::time::timeout(self.limits.stop, &mut task).await {
                Ok(Ok(Ok(()))) => continue,
                Ok(Ok(Err(error))) => {
                    steps.push((name.clone(), step));
                    error
                }
                Ok(Err(error)) if error.is_panic() => words(&*error.into_panic()),
                Ok(Err(error)) => error.to_string(),
                Err(_) => {
                    task.abort();
                    "cleanup timed out".to_owned()
                }
            };
            let detail = format!("{name}: {error}");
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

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
};

type Source = Arc<
    dyn Fn(Caller, &[u8], Parts) -> Result<BoxFuture<'static, Result<(), Failure>>, Failure>
        + Send
        + Sync,
>;
type Heard = Arc<dyn Fn() + Send + Sync>;
type PerPlugin = Box<dyn Fn(&str) + Send + Sync>;
type Forget = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;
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
    forget: Vec<Forget>,
    undoes: Option<Undoes>,
    holders_changed: Vec<Heard>,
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

    pub fn release(&self, plugin: &str) -> Vec<String> {
        self.each(|module| module.release.iter().for_each(|release| release(plugin)))
    }

    pub fn run_ended(&self, plugin: &str) -> Vec<String> {
        self.each(|module| module.run_ended.iter().for_each(|end| end(plugin)))
    }

    pub fn close_files(&self, plugin: &str) -> Vec<String> {
        self.each(|module| module.close_files.iter().for_each(|close| close(plugin)))
    }

    pub fn forgets(&self) -> Vec<(String, Forget)> {
        let modules = self.modules.iter().rev();
        let all = modules.flat_map(|module| {
            let forgets = module.forget.iter();
            forgets.map(|forget| (module.name.clone(), Arc::clone(forget)))
        });
        all.collect()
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

    fn each(&self, run: impl Fn(&Module)) -> Vec<String> {
        let failed = self.modules.iter().rev().filter_map(|module| {
            let panic = catch_unwind(AssertUnwindSafe(|| run(module))).err()?;
            Some(format!("{}: {}", module.name, words(&*panic)))
        });
        failed.collect()
    }
}

pub(crate) fn forget_all(forgets: Vec<(String, Forget)>, plugin: &str) -> Vec<String> {
    let failed = forgets.into_iter().filter_map(|(name, forget)| {
        let done = catch_unwind(AssertUnwindSafe(|| forget(plugin)))
            .unwrap_or_else(|panic| Err(words(&*panic)));
        Some(format!("{name}: {}", done.err()?))
    });
    failed.collect()
}

#[derive(Default)]
pub struct Ctx {
    wires: HashMap<&'static str, Arc<dyn Wire>>,
    sources: HashMap<(&'static str, &'static str), Sourced>,
    listeners: HashMap<&'static str, Listener>,
    run_ended: Vec<PerPlugin>,
    close_files: Vec<PerPlugin>,
    forget: Vec<Forget>,
    undoes: Option<Undoes>,
    holders_changed: Vec<Heard>,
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
        self.run_ended.push(Box::new(end));
    }

    pub fn close_files(&mut self, close: impl Fn(&str) + Send + Sync + 'static) {
        self.close_files.push(Box::new(close));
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

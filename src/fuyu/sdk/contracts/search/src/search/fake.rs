use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure};

use super::{Done, Hit, Listed, Open, Pick, Query, Search};

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;

#[derive(Default)]
struct Tables {
    opened: Vec<Open>,
    asked: Vec<Query>,
    picked: Vec<Pick>,
    sources: Vec<Listed>,
    hits: Vec<Hit>,
}

/// For tests of plugins that use search: it answers what the test put in and records the rest.
#[derive(Default)]
pub struct FakeSearch(Mutex<Tables>);

impl FakeSearch {
    fn lock(&self) -> MutexGuard<'_, Tables> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The sources there are from here on.
    pub fn set_sources(&self, sources: Vec<Listed>) {
        self.lock().sources = sources;
    }

    /// What every search finds from here on.
    pub fn set_hits(&self, hits: Vec<Hit>) {
        self.lock().hits = hits;
    }

    /// Every time search was opened.
    pub fn opened(&self) -> Vec<Open> {
        self.lock().opened.clone()
    }

    /// Every search so far.
    pub fn asked(&self) -> Vec<Query> {
        self.lock().asked.clone()
    }

    /// Everything that was run.
    pub fn picked(&self) -> Vec<Pick> {
        self.lock().picked.clone()
    }
}

impl Search for FakeSearch {
    fn open(&self, _caller: Caller, request: Open) -> Reply<'_, ()> {
        Box::pin(async move {
            self.lock().opened.push(request);
            Ok(())
        })
    }

    fn sources(&self, _caller: Caller, (): ()) -> Reply<'_, Vec<Listed>> {
        Box::pin(async move { Ok(self.lock().sources.clone()) })
    }

    fn query(&self, _caller: Caller, request: Query) -> Reply<'_, Vec<Hit>> {
        Box::pin(async move {
            let mut tables = self.lock();
            tables.asked.push(request);
            Ok(tables.hits.clone())
        })
    }

    fn run(&self, _caller: Caller, request: Pick) -> Reply<'_, Done> {
        Box::pin(async move {
            self.lock().picked.push(request);
            Ok(Done::default())
        })
    }
}

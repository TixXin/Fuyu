#![allow(dead_code)]

use std::sync::{Arc, Mutex, PoisonError};

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Point, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_data::fs::{At, Contents, Edit, FakeFs, Fs, FsV1, KnownDirs, Listing, Put, Read, Remove, Rename, Stat, Status};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use serde_json::Value;
use teleprompter::Teleprompter;

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const FIXED_NOW: u64 = 1_800_000_000_000;
pub const OWN_SCRIPTS: &str = "data/test-plugin/scripts.json";
pub const OWN_BAK: &str = "data/test-plugin/scripts.json.bak";

pub fn page() -> Surface {
    Surface::page("main")
}

pub fn window() -> Surface {
    Surface::new(Point::Window, "prompter")
}

pub fn settings() -> Surface {
    Surface::new(Point::Settings, "scripts")
}

pub fn bar() -> Surface {
    Surface::new(Point::Collapsed, "bar")
}

pub fn due(id: &str, now_ms: u64) -> Due {
    Due {
        id: id.to_owned(),
        seq: 1,
        due_ms: now_ms as i64,
        fired_ms: now_ms as i64,
        missed: false,
    }
}

#[derive(Default)]
pub struct FaultyFs {
    pub inner: FakeFs,
    fail_reads: Mutex<Option<Failure>>,
    fail_writes: Mutex<Option<Failure>>,
}

impl FaultyFs {
    pub fn set_fail_reads(&self, err: Option<Failure>) {
        *self.fail_reads.lock().unwrap_or_else(PoisonError::into_inner) = err;
    }

    pub fn set_fail_writes(&self, err: Option<Failure>) {
        *self.fail_writes.lock().unwrap_or_else(PoisonError::into_inner) = err;
    }
}

impl Fs for FaultyFs {
    fn read(&self, caller: Caller, request: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        if let Some(err) = self.fail_reads.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            return Box::pin(std::future::ready(Err(err)));
        }
        self.inner.read(caller, request)
    }

    fn write(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        if let Some(err) = self.fail_writes.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            return Box::pin(std::future::ready(Err(err)));
        }
        self.inner.write(caller, request)
    }

    fn edit(&self, caller: Caller, request: Edit) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.edit(caller, request)
    }

    fn undo(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<bool, Failure>> {
        self.inner.undo(caller, request)
    }

    fn append(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        if let Some(err) = self.fail_writes.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            return Box::pin(std::future::ready(Err(err)));
        }
        self.inner.append(caller, request)
    }

    fn list(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<Listing, Failure>> {
        self.inner.list(caller, request)
    }

    fn stat(&self, caller: Caller, request: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> {
        self.inner.stat(caller, request)
    }

    fn create_dir(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.create_dir(caller, request)
    }

    fn rename(&self, caller: Caller, request: Rename) -> BoxFuture<'_, Result<(), Failure>> {
        if let Some(err) = self.fail_writes.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            return Box::pin(std::future::ready(Err(err)));
        }
        self.inner.rename(caller, request)
    }

    fn remove(&self, caller: Caller, request: Remove) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.remove(caller, request)
    }

    fn trash(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.trash(caller, request)
    }

    fn known_dirs(&self, caller: Caller, request: ()) -> BoxFuture<'_, Result<KnownDirs, Failure>> {
        self.inner.known_dirs(caller, request)
    }
}

pub struct World {
    pub fake: Fake<Teleprompter>,
    pub fs: Arc<FaultyFs>,
    pub timer: Arc<FakeTimer>,
    pub island: Arc<FakeIsland>,
    pub legacy: Arc<FakeLegacy>,
}

pub struct Builder {
    locale: String,
    settings: Vec<(String, Value)>,
    state: Option<Value>,
    fs: Arc<FaultyFs>,
    timer: Arc<FakeTimer>,
    island: Arc<FakeIsland>,
    legacy: Arc<FakeLegacy>,
}

impl Builder {
    pub fn new() -> Self {
        Self {
            locale: "zh-CN".to_owned(),
            settings: Vec::new(),
            state: None,
            fs: Arc::new(FaultyFs::default()),
            timer: Arc::new(FakeTimer::default()),
            island: Arc::new(FakeIsland::default()),
            legacy: Arc::new(FakeLegacy::default()),
        }
    }

    pub fn locale(mut self, locale: &str) -> Self {
        self.locale = locale.to_owned();
        self
    }

    pub fn setting(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.settings.push((key.to_owned(), value.into()));
        self
    }

    pub fn state(mut self, state: Value) -> Self {
        self.state = Some(state);
        self
    }

    pub fn fs(mut self, fs: Arc<FaultyFs>) -> Self {
        self.fs = fs;
        self
    }

    pub fn legacy(mut self, legacy: Arc<FakeLegacy>) -> Self {
        self.legacy = legacy;
        self
    }

    pub fn start(self) -> World {
        let mut fake = Fake::<Teleprompter>::new()
            .manifest(CARGO)
            .locale(&self.locale)
            .at(FIXED_NOW)
            .serve::<FsV1>(self.fs.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<LegacyV1>(self.legacy.clone());
        for (key, value) in self.settings {
            fake = fake.setting(&key, value);
        }
        if let Some(state) = self.state {
            fake = fake.state(state);
        }
        World {
            fake: fake.start(),
            fs: self.fs,
            timer: self.timer,
            island: self.island,
            legacy: self.legacy,
        }
    }
}

pub fn fresh() -> World {
    Builder::new().start()
}

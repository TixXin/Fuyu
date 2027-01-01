use std::{sync::{Arc, Mutex}, task::{Context, Poll, Waker}};

use fuyu_api::{
    BoxFuture, Failure, Inbound, Manifest, PluginRuntime::{self, Node, Rust}, Setting, SettingKind,
    SettingsOptions, SettingsQuery,
};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::Values;
use crate::{
    Kernel, Package, Running, Status, fake::World, lock, shared::UnitHandle,
    unit::{Msg, OptionCaller::{self, Direct, Loader}, Phase, Unit, UnitSeed},
};

mod delivery;
mod lifecycle;
mod saving;

const ID: &str = "@one/screens";
const OTHER: &str = "@two/screens";
type Request = BoxFuture<'static, Result<SettingsOptions, Failure>>;

fn manifest(id: &str, runtime: PluginRuntime) -> Manifest {
    let text = |name: &str, value: &str| {
        Setting::new(name.into(), SettingKind::Text, Default::default()).with_default(json!(value))
    };
    let select = |name: &str, source: &str| {
        Setting::new(name.into(), SettingKind::Select, Default::default())
            .with_default(json!("auto")).with_extra([
                ("options_from".into(), json!("choices")),
                ("depends_on".into(), json!([source])),
                ("searchable".into(), json!(true)),
            ].into())
    };
    let mut style = select("style", "theme");
    style.extra.insert("show_if".into(), json!({"key":"screen","is":"left"}));
    style.extra.insert("disabled_if".into(), json!({"key":"screen","is":"right"}));
    Manifest::new(id.into(), "1".into(), "MIT".into(), Default::default(), Default::default(), "i".into())
        .with_runtime(runtime).with_settings(vec![
            text("screen", "left"), text("theme", "dark"), text("note", ""),
            select("layout", "screen"), style,
        ])
}

fn query(key: &str, value: &str, word: &str) -> SettingsQuery {
    let source = if key == "layout" { "screen" } else { "theme" };
    SettingsQuery {
        key: key.into(), options_from: "choices".into(), query: word.into(),
        values: [(source.into(), json!(value))].into(),
    }
}

fn layout(screen: &str) -> SettingsQuery {
    query("layout", screen, "")
}

fn post<T>(request: &mut BoxFuture<'static, T>) {
    assert!(request.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
}

fn ready<T>(mut request: BoxFuture<'static, T>) -> T {
    let Poll::Ready(result) = request.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
        panic!("应当已收到回执")
    };
    result
}

fn failed(request: Request, reason: &str) {
    let error = ready(request).unwrap_err();
    assert!(error.is(reason), "{error:?}");
}

fn done(id: u64, key: &str, value: &str) -> Value {
    json!({"done":{"id":id,"body":{"key":key,"items":[value]}}})
}

#[derive(Debug, PartialEq)]
enum Event {
    Call(u64, SettingsQuery),
    Cancel(u64),
    Settings(Value),
    Drive,
    Command(u64),
    Expired,
}

use Event::*;

#[derive(Default)]
struct Author {
    settings: Mutex<Values>,
    batches: Mutex<Vec<Vec<Event>>>,
}

impl Running for Author {
    fn stop(&self) {}

    fn turn(&self, count: u32, batch: Vec<u8>) {
        assert!(batch.len() <= crate::BATCH_LIMIT && count > 0);
        let messages: Vec<Inbound> = serde_json::from_slice(&batch).unwrap();
        assert_eq!(count as usize, messages.len());
        let mut events = Vec::new();
        let mut known = lock(&self.settings);
        for message in messages {
            events.push(match message {
                Inbound::Call { id, service, method, body, caller } => {
                    assert!(caller.is_empty());
                    assert_eq!(service, Inbound::SETTINGS_SERVICE);
                    assert_eq!(method, Inbound::SETTINGS_OPTIONS);
                    let query: SettingsQuery = serde_json::from_str(body.get()).unwrap();
                    for (key, value) in &query.values {
                        assert_eq!(known.get(key), Some(value));
                    }
                    Call(id, query)
                }
                Inbound::Cancel { id } => Cancel(id),
                Inbound::Settings { values } => {
                    *known = values;
                    Settings(known["screen"].clone())
                }
                Inbound::Drive { .. } => Drive,
                Inbound::Command { id, .. } => Command(id),
                Inbound::Closed { why: fuyu_api::Closed::Expired, .. } => Expired,
                _ => panic!("意外消息"),
            });
        }
        lock(&self.batches).push(events);
    }
}

struct Rig {
    kernel: Arc<Kernel>,
    unit: Unit,
    mail: mpsc::UnboundedReceiver<Msg>,
    author: Arc<Author>,
}

impl Rig {
    fn new(world: &World, id: &str, runtime: PluginRuntime) -> Self {
        let kernel = world.kernel.clone();
        let (tx, mail) = mpsc::unbounded_channel();
        let seed = UnitSeed {
            id: id.into(), shared: kernel.0.clone(), tx,
            status: Arc::new(Mutex::new(Status::Off { why: None })), slowed: Arc::default(),
        };
        let unit = Unit::new(&seed);
        let package = Arc::new(Package {
            id: id.into(), folder: kernel.0.packages().join(id),
            code: Some("sample".into()), manifest: Arc::new(manifest(id, runtime)),
        });
        {
            let mut book = lock(&kernel.0.book);
            let entry = json!({"version":"1","since":1,"folder":id,"runtime":runtime});
            book.roster.plugins.insert(id.into(), serde_json::from_value(entry).unwrap());
            book.packages.insert(seed.id.clone(), package.clone());
            book.units.insert(seed.id, UnitHandle {
                tx: seed.tx, status: seed.status, slowed: seed.slowed,
                gate: Arc::default(), task: Arc::default(),
            });
        }
        let mut rig = Self { kernel, unit, mail, author: Arc::default() };
        rig.unit.turn_on(package, false);
        rig.running();
        rig
    }

    fn running(&mut self) {
        self.unit.run += 1;
        *lock(&self.author.settings) = self.unit.settings.clone();
        self.unit.copy = Some(self.author.clone());
        self.unit.phase = Phase::Running;
        self.unit.show(Status::Running);
    }

    fn package(&self) -> Arc<Package> {
        self.unit.package.clone().unwrap()
    }

    fn handle(&self) -> UnitHandle {
        lock(&self.kernel.0.book).units[&self.unit.id].clone()
    }

    fn request(&self, caller: OptionCaller, query: SettingsQuery) -> Request {
        let owner = self.package().manifest.clone();
        match caller {
            Direct => self.kernel.settings_options_for(owner, query),
            Loader => self.kernel.load_settings_options(owner, query),
        }
    }

    fn send(&self, caller: OptionCaller, query: SettingsQuery) -> Request {
        let mut request = self.request(caller, query);
        let before = self.mail.len();
        post(&mut request);
        assert_eq!(self.mail.len(), before + 1);
        request
    }

    fn release(&self, replies: Vec<Value>) {
        self.unit.tx.send(Msg::Answer {
            run: self.unit.run, bytes: serde_json::to_vec(&replies).unwrap(), last: true, consumed: None,
        }).unwrap();
    }

    async fn step(&mut self) {
        let msg = self.mail.try_recv().unwrap();
        self.unit.hear(msg).await;
        self.unit.tick().await;
        self.unit.pump();
    }

    async fn answer(&mut self, replies: Vec<Value>) {
        assert!(self.mail.is_empty());
        self.release(replies);
        self.step().await;
    }

    fn previous(&mut self) {
        self.unit.say(&Inbound::Drive { name: "x".into(), value: 0., final_value: true });
        self.unit.pump();
        self.batch(vec![Drive]);
    }

    fn batch(&self, expected: Vec<Event>) {
        let actual = std::mem::take(&mut *lock(&self.author.batches));
        assert_eq!(actual, [expected]);
    }

    fn quiet(&self) {
        assert!(lock(&self.author.batches).is_empty());
        assert!(self.unit.calm() && self.mail.is_empty());
    }

    async fn success(&mut self, screen: &str, id: u64) {
        let request = self.send(Direct, layout(screen));
        self.step().await;
        self.batch(vec![Call(id, layout(screen))]);
        self.answer(vec![done(id, "layout", "wide")]).await;
        assert_eq!(ready(request).unwrap().items, [json!("wide")]);
        self.quiet();
    }
}

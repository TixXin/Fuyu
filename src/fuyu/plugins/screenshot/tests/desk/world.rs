#![allow(dead_code)]

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use fuyu_contracts_capture::actions::Run;
use fuyu_contracts_plugins::commands::{CommandsV1, Plugin as Installed};
use fuyu_plugin::Runtime;
use fuyu_plugin::api::{
    Caller, Closed, Contract, Failure, Inbound, Outbound, PROTOCOL, Parts, Point, Signal, Start, Surface,
    UserAct, Wire, raw, read_batch,
};
use fuyu_plugin::view::{Action, Banner, Rows};
use fuyu_system_base::blob::BlobV1;
use fuyu_system_base::timer::TimerV1;
use fuyu_system_capture::pick::{Picked, ScreenPickV1, Shot, What};
use fuyu_system_capture::screen::ScreenV1;
use fuyu_system_data::fs::FsV1;
use fuyu_system_desktop::windows::WindowsV1;
use fuyu_system_image::image::ImageV1;
use fuyu_system_image::ocr::OcrV1;
use fuyu_system_input::clipboard::ClipboardV1;
use fuyu_system_input::hotkey::HotkeyV1;
use fuyu_system_integration::shell::ShellIntegrationV1;
use fuyu_system_legacy::LegacyV1;
use screenshot::{Act, Screenshot};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::{Desk, NOW, PICTURE, area};

pub const OWNER: &str = "@fuyu/screenshot";

fn wire<C: Contract>(api: Arc<C::Api>) -> (String, Arc<dyn Wire>) {
    (C::NAME.to_owned(), C::serve(api))
}

fn default_settings() -> BTreeMap<String, Value> {
    BTreeMap::from([
        ("afterSelect".to_owned(), Value::from("toolbar")),
        ("delaySeconds".to_owned(), Value::from(3)),
        ("saveFolder".to_owned(), Value::from("")),
        ("saveFormat".to_owned(), Value::from("png")),
        ("fileName".to_owned(), Value::from("")),
        ("cardSeconds".to_owned(), Value::from(3)),
        ("historyDays".to_owned(), Value::from(7)),
        ("historyText".to_owned(), Value::from(true)),
        ("guides".to_owned(), Value::from(true)),
        ("shortcutPanel".to_owned(), Value::from(true)),
        ("printScreen".to_owned(), Value::from(false)),
        ("color".to_owned(), Value::from("FF3B30")),
        ("level".to_owned(), Value::from("medium")),
        ("fill".to_owned(), Value::from("none")),
        ("boxed".to_owned(), Value::from(false)),
    ])
}

pub struct Builder {
    pub desk: Desk,
    locale: String,
    data_dir: String,
    settings: BTreeMap<String, Value>,
    state: Option<Value>,
}

impl Builder {
    pub fn new() -> Self {
        Self {
            desk: Desk::new(),
            locale: "zh-CN".to_owned(),
            data_dir: String::new(),
            settings: default_settings(),
            state: None,
        }
    }

    pub fn locale(mut self, locale: &str) -> Self {
        self.locale = locale.to_owned();
        self
    }

    pub fn data_dir(mut self, dir: &str) -> Self {
        self.data_dir = dir.to_owned();
        self
    }

    pub fn setting(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.settings.insert(key.to_owned(), value.into());
        self
    }

    pub fn state(mut self, state: Value) -> Self {
        self.state = Some(state);
        self
    }

    pub fn plugins(self, plugins: &[(&str, bool)]) -> Self {
        let list = plugins
            .iter()
            .map(|(id, on)| Installed { id: (*id).to_owned(), title: (*id).to_owned(), on: *on })
            .collect();
        self.desk.commands.set_plugins(list);
        self
    }

    pub fn start(self) -> World {
        World::boot(self)
    }
}

pub struct World {
    pub desk: Desk,
    runtime: Runtime<Screenshot>,
    services: BTreeMap<String, Arc<dyn Wire>>,
    watches: BTreeMap<(String, String), Vec<u64>>,
    placed: BTreeMap<Surface, Value>,
    inbox: VecDeque<Inbound>,
    done: BTreeMap<u64, Result<Value, Failure>>,
    pub published: Vec<(String, String, Value)>,
    pub state: Option<Value>,
    pub serves: Vec<String>,
    next: u64,
}

impl World {
    fn boot(builder: Builder) -> Self {
        let d = &builder.desk;
        let services = BTreeMap::from([
            wire::<ScreenPickV1>(d.pick.clone()),
            wire::<ScreenV1>(d.screen.clone()),
            wire::<LegacyV1>(d.legacy.clone()),
            wire::<BlobV1>(d.blob.clone()),
            wire::<FsV1>(d.fs.clone()),
            wire::<ClipboardV1>(d.clipboard.clone()),
            wire::<ImageV1>(d.image.clone()),
            wire::<OcrV1>(d.ocr.clone()),
            wire::<TimerV1>(d.timer.clone()),
            wire::<HotkeyV1>(d.hotkey.clone()),
            wire::<ShellIntegrationV1>(d.shell.clone()),
            wire::<WindowsV1>(d.windows.clone()),
            wire::<CommandsV1>(d.commands.clone()),
        ]);
        let mut runtime = Runtime::default();
        runtime.set_clock(NOW);
        let mut world = Self {
            desk: builder.desk,
            runtime,
            services,
            watches: BTreeMap::new(),
            placed: BTreeMap::new(),
            inbox: VecDeque::new(),
            done: BTreeMap::new(),
            published: Vec::new(),
            state: builder.state.clone(),
            serves: Vec::new(),
            next: 10,
        };
        let state = builder.state.as_ref().map(|s| raw(s).expect("state"));
        world.send(Inbound::Start(Box::new(Start {
            id: 1,
            protocol: PROTOCOL,
            settings: builder.settings,
            state,
            memory: None,
            locale: builder.locale,
            utc_offset_min: 480,
            data_dir: builder.data_dir,
            system: "windows".to_owned(),
        })));
        let ready = world.done.remove(&1).expect("start answer").expect("started");
        world.serves = serde_json::from_value(ready["serves"].clone()).unwrap_or_default();
        world
    }

    fn alloc(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    pub fn send(&mut self, message: Inbound) {
        self.send_batch(vec![message]);
    }

    pub fn send_batch(&mut self, batch: Vec<Inbound>) {
        let first = serde_json::to_vec(&batch).expect("in");
        let out = serde_json::to_vec(&self.runtime.turn(read_batch(&first))).expect("out");
        for message in read_batch::<Outbound>(&out) {
            self.take(message.expect("outbound"));
        }
        for _ in 0..2_000 {
            let Some(message) = self.inbox.pop_front() else { return };
            let wire = serde_json::to_vec(&[message]).expect("in");
            let out = serde_json::to_vec(&self.runtime.turn(read_batch(&wire))).expect("out");
            for message in read_batch::<Outbound>(&out) {
                self.take(message.expect("outbound"));
            }
        }
        panic!("did not settle");
    }

    fn take(&mut self, message: Outbound) {
        match message {
            Outbound::Done { id, body } => drop(self.done.insert(id, Ok(serde_json::from_str(body.get()).expect("done")))),
            Outbound::Failed { id, failure } => drop(self.done.insert(id, Err(failure))),
            Outbound::Publish { service, signal, body, .. } => {
                self.published.push((service, signal, serde_json::from_str(body.get()).expect("pub")));
            }
            Outbound::State { body } => self.state = Some(serde_json::from_str(body.get()).expect("state")),
            Outbound::Watch { id, service, signal, .. } => self.watches.entry((service, signal)).or_default().push(id),
            Outbound::Unwatch { id } => self.watches.values_mut().for_each(|ids| ids.retain(|x| *x != id)),
            Outbound::Put { surface, content } => drop(self.placed.insert(surface, serde_json::from_str(content.get()).expect("put"))),
            Outbound::Remove { surface } => drop(self.placed.remove(&surface)),
            Outbound::Call { id, service, method, body, .. } => {
                if let Some(wire) = self.services.get(&service).cloned() {
                    self.answer(&*wire, id, &method, body.get());
                }
            }
            _ => {}
        }
    }

    fn answer(&mut self, wire: &dyn Wire, id: u64, method: &str, body: &str) {
        let parts = Arc::new(Mutex::new(Vec::new()));
        let keep = Arc::clone(&parts);
        let out = Parts::new(Arc::new(move |part| keep.lock().expect("parts").push(part)));
        let caller = Caller::of(&Arc::from(OWNER));
        let mut future = wire.call(caller, method, body.as_bytes().to_vec(), out);
        let Poll::Ready(result) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
            panic!("{method} did not answer");
        };
        for part in parts.lock().expect("parts").drain(..) {
            let val: Value = serde_json::from_slice(&part).expect("part");
            self.inbox.push_back(Inbound::Part { id, body: raw(&val).expect("raw") });
        }
        self.inbox.push_back(match result {
            Ok(bytes) => {
                let val: Value = serde_json::from_slice(&bytes).expect("ok");
                Inbound::Done { id, body: raw(&val).expect("raw") }
            }
            Err(failure) => Inbound::Failed { id, failure },
        });
    }

    pub fn call_raw(&mut self, caller: Vec<String>, service: &str, method: &str, body: &impl Serialize) -> Result<Value, Failure> {
        let id = self.alloc();
        self.send(Inbound::Call {
            id,
            service: service.to_owned(),
            method: method.to_owned(),
            body: raw(body).expect("body"),
            caller,
        });
        self.done.remove(&id).expect("call answered")
    }

    pub fn call<T: DeserializeOwned>(&mut self, from: &str, service: &str, method: &str, body: &impl Serialize) -> Result<T, Failure> {
        self.call_raw(vec![from.to_owned()], service, method, body)
            .map(|val| serde_json::from_value(val).expect("decode"))
    }

    pub fn call_many<T: DeserializeOwned>(&mut self, from: &str, service: &str, method: &str, bodies: &[impl Serialize]) -> Vec<Result<T, Failure>> {
        let mut ids = Vec::with_capacity(bodies.len());
        let mut batch = Vec::with_capacity(bodies.len());
        for body in bodies {
            let id = self.alloc();
            ids.push(id);
            batch.push(Inbound::Call {
                id,
                service: service.to_owned(),
                method: method.to_owned(),
                body: raw(body).expect("body"),
                caller: vec![from.to_owned()],
            });
        }
        self.send_batch(batch);
        ids.into_iter()
            .map(|id| self.done.remove(&id).expect("answered").map(|v| serde_json::from_value(v).expect("decode")))
            .collect()
    }

    pub fn emit<Q, T: Serialize>(&mut self, signal: Signal<Q, T>, value: &T) {
        let ids = self.watches.get(&(signal.service.to_owned(), signal.name.to_owned())).cloned().unwrap_or_default();
        for watch in ids {
            let seq = self.alloc();
            self.send(Inbound::Signal { watch, seq, body: raw(value).expect("sig") });
        }
    }

    pub fn command(&mut self, name: &str) {
        let id = self.alloc();
        self.send(Inbound::Command { id, command: name.to_owned(), input: None });
        self.done.remove(&id).expect("cmd").expect("cmd ok");
    }

    pub fn act_on(&mut self, surface: Surface, act: &Act) {
        let seq = self.alloc();
        let user = UserAct { action: Action::of(act), ..UserAct::default() };
        self.send(Inbound::Act { seq, surface, act: user });
    }

    pub fn close_banner(&mut self, id: &str, why: Closed) {
        let surface = Surface::new(Point::Banner, id);
        self.placed.remove(&surface);
        self.send(Inbound::Closed { surface, why });
    }

    pub fn rows(&mut self, list: &str, from: u32, to: u32) -> Rows {
        let id = self.alloc();
        self.send(Inbound::Rows { id, surface: Surface::page("main"), list: list.to_owned(), from, to });
        serde_json::from_value(self.done.remove(&id).expect("rows").expect("rows ok")).expect("rows")
    }

    pub fn banner(&self, id: &str) -> Option<Banner> {
        self.placed.get(&Surface::new(Point::Banner, id)).map(|v| serde_json::from_value(v.clone()).expect("banner"))
    }

    pub fn shot(&self) -> Shot {
        let blob = self.desk.blob.put(OWNER, PICTURE.to_vec());
        Shot { blob, area: area(), display: "1".to_owned(), window: None }
    }

    pub fn finish_shot(&mut self) {
        let shot = self.shot();
        let session = self.desk.pick.opens().len() as u64;
        self.emit(ScreenPickV1::picked(), &Picked { session, what: What::Done(shot) });
    }

    pub fn press_toolbar(&mut self, button: &str) {
        let shot = self.shot();
        let session = self.desk.pick.opens().len() as u64;
        self.emit(ScreenPickV1::picked(), &Picked { session, what: What::Button { button: button.to_owned(), shot } });
    }

    pub fn wanted_count(&self) -> usize {
        self.published.iter().filter(|(s, n, _)| s == "screenshot.actions/v1" && n == "wanted").count()
    }

    pub fn runs(&self) -> Vec<Run> {
        self.published
            .iter()
            .filter(|(s, n, _)| s == "screenshot.actions/v1" && n == "run")
            .map(|(_, _, v)| serde_json::from_value(v.clone()).expect("run"))
            .collect()
    }
}

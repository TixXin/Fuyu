#![allow(dead_code)]

pub mod phone;

use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

use fuyu_contracts_agents::approvals::{Approval, Decide, Grant};
use fuyu_contracts_agents::control::{ControlV1, FakeControl};
use fuyu_contracts_agents::keep_awake::{FakeKeepAwake, KeepAwakeV1};
use fuyu_contracts_agents::transcript::{FakeTranscripts, TranscriptV1};
use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Point, Surface};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::crypto::{CryptoV1, FakeCrypto, public_of};
use fuyu_system_machine::secrets::{FakeSecrets, Get, Secrets, SecretsV1};
use mobile_bridge::MobileBridge;
use mobile_bridge::services::{Approvals, ApprovalsV1, Lan, LanV1, Links, LinksV1};
use mobile_bridge::wanted::lan::{Announce, Card, Here};
use mobile_bridge::wanted::links::{Close, Dial, Happened, HangUp, Hold, Listen, Listening, Send, TAKEN};
use mobile_bridge::wire::{b64, decode_json};
use serde_json::{Value, json};

use self::phone::{Phone, With};

pub const CARGO: &str = include_str!("../../../Cargo.toml");
pub const NOW: u64 = 1_800_000_000_000;

#[derive(Default)]
pub struct Net {
    pub listening: Option<Listen>,
    pub listened: usize,
    pub refuses: Option<&'static str>,
    pub open: Vec<u64>,
    pub sent: Vec<(u64, Value)>,
    pub closed: Vec<(u64, u16, String)>,
    pub holds: Vec<(u64, u32)>,
    pub dials: Vec<Dial>,
    pub announced: Option<Announce>,
    pub announces: usize,
    pub waiting: Vec<Approval>,
    pub grant: Grant,
    pub decided: Vec<Decide>,
    pub decision: Option<&'static str>,
}

#[derive(Default)]
pub struct FakeNet(Mutex<Net>);

impl FakeNet {
    pub fn net(&self) -> MutexGuard<'_, Net> {
        self.0.lock().unwrap()
    }
}

fn ready<T: std::marker::Send + 'static>(done: Result<T, Failure>) -> BoxFuture<'static, Result<T, Failure>> {
    Box::pin(std::future::ready(done))
}

impl Links for FakeNet {
    fn listen(&self, _caller: Caller, listen: Listen) -> BoxFuture<'_, Result<Listening, Failure>> {
        let mut net = self.net();
        if let Some(code) = net.refuses {
            return ready(Err(Failure::new(code, "the port cannot be opened")));
        }
        net.listened += 1;
        let port = listen.port;
        net.listening = Some(listen);
        ready(Ok(Listening { port }))
    }

    fn unlisten(&self, _caller: Caller, _nothing: ()) -> BoxFuture<'_, Result<(), Failure>> {
        self.net().listening = None;
        ready(Ok(()))
    }

    fn dial(&self, _caller: Caller, dial: Dial) -> BoxFuture<'_, Result<(), Failure>> {
        self.net().dials.push(dial);
        ready(Ok(()))
    }

    fn hang_up(&self, _caller: Caller, hang_up: HangUp) -> BoxFuture<'_, Result<(), Failure>> {
        self.net().dials.retain(|dial| dial.name != hang_up.name);
        ready(Ok(()))
    }

    fn send(&self, _caller: Caller, send: Send) -> BoxFuture<'_, Result<(), Failure>> {
        let mut net = self.net();
        if !net.open.contains(&send.link) {
            return ready(Err(Failure::new("gone", "the link is closed")));
        }
        net.sent.push((send.link, serde_json::from_str(&send.text).unwrap()));
        ready(Ok(()))
    }

    fn hold(&self, _caller: Caller, hold: Hold) -> BoxFuture<'_, Result<(), Failure>> {
        self.net().holds.push((hold.link, hold.for_ms));
        ready(Ok(()))
    }

    fn close(&self, _caller: Caller, close: Close) -> BoxFuture<'_, Result<(), Failure>> {
        let mut net = self.net();
        net.open.retain(|link| *link != close.link);
        net.closed.push((close.link, close.code, close.reason));
        ready(Ok(()))
    }

    fn list(&self, _caller: Caller, _nothing: ()) -> BoxFuture<'_, Result<Vec<u64>, Failure>> {
        ready(Ok(self.net().open.clone()))
    }
}

impl Lan for FakeNet {
    fn announce(&self, _caller: Caller, announce: Announce) -> BoxFuture<'_, Result<(), Failure>> {
        let mut net = self.net();
        net.announced = Some(announce);
        net.announces += 1;
        ready(Ok(()))
    }

    fn quiet(&self, _caller: Caller, _nothing: ()) -> BoxFuture<'_, Result<(), Failure>> {
        self.net().announced = None;
        ready(Ok(()))
    }
}

impl Approvals for FakeNet {
    fn list(&self, _caller: Caller, _nothing: ()) -> BoxFuture<'_, Result<Vec<Approval>, Failure>> {
        ready(Ok(self.net().waiting.clone()))
    }

    fn grant(&self, _caller: Caller, _nothing: ()) -> BoxFuture<'_, Result<Grant, Failure>> {
        ready(Ok(self.net().grant))
    }

    fn decide(&self, _caller: Caller, decide: Decide) -> BoxFuture<'_, Result<(), Failure>> {
        let mut net = self.net();
        net.decided.push(decide);
        ready(net.decision.map_or(Ok(()), |code| Err(Failure::new(code, "refused by the computer"))))
    }
}

fn at_once<T>(answer: impl Future<Output = T>) -> T {
    match pin!(answer).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the fake answers at once"),
    }
}

pub struct World {
    pub fake: Fake<MobileBridge>,
    pub crypto: Arc<FakeCrypto>,
    pub net: Arc<FakeNet>,
    pub secrets: Arc<FakeSecrets>,
    pub legacy: Arc<FakeLegacy>,
    pub fs: Arc<FakeFs>,
    pub control: Arc<FakeControl>,
    pub transcripts: Arc<FakeTranscripts>,
    pub awake: Arc<FakeKeepAwake>,
    pub fs_silent: bool,
    last_link: u64,
    read: usize,
}

pub fn here() -> Here {
    let card = |name: &str, address: &str| Card {
        name: name.into(),
        address: address.into(),
        netmask: "255.255.255.0".into(),
        mac: "0a-1b-2c-3d-4e-5f".into(),
        internal: false,
    };
    Here { host: "DESK".into(), cards: vec![card("Ethernet", "192.168.1.5"), card("Tailscale", "100.101.2.3")] }
}

pub fn page() -> Surface {
    Surface::new(Point::Settings, "phone")
}

impl World {
    pub fn new() -> World {
        World::with(|world| world.fake = std::mem::take(&mut world.fake).setting("enabled", true))
    }

    pub fn relayed() -> World {
        World::with(|world| {
            let fake = std::mem::take(&mut world.fake).setting("enabled", true).setting("relay", true);
            world.fake = fake.setting("relayUrl", "wss://relay.example/ws");
        })
    }

    pub fn with(change: impl FnOnce(&mut World)) -> World {
        let mut world = World {
            fake: Fake::new().manifest(CARGO).at(NOW),
            crypto: Arc::default(),
            net: Arc::default(),
            secrets: Arc::default(),
            legacy: Arc::default(),
            fs: Arc::default(),
            control: Arc::default(),
            transcripts: Arc::default(),
            awake: Arc::default(),
            fs_silent: false,
            last_link: 0,
            read: 0,
        };
        change(&mut world);
        world.open_plugin(None);
        world.fake.emit(LanV1::here(), &here());
        world
    }

    fn open_plugin(&mut self, state: Option<(Value, Option<Value>)>) {
        let mut fake = std::mem::take(&mut self.fake)
            .serve::<CryptoV1>(self.crypto.clone())
            .serve::<LinksV1>(self.net.clone())
            .serve::<LanV1>(self.net.clone())
            .serve::<ApprovalsV1>(self.net.clone())
            .serve::<SecretsV1>(self.secrets.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<ControlV1>(self.control.clone())
            .serve::<TranscriptV1>(self.transcripts.clone())
            .serve::<KeepAwakeV1>(self.awake.clone());
        if !self.fs_silent {
            fake = fake.serve::<FsV1>(self.fs.clone());
        }
        if let Some((state, memory)) = state {
            fake = fake.state(state);
            if let Some(memory) = memory {
                fake = fake.memory(memory);
            }
        }
        self.fake = fake.start();
    }

    pub fn secret(&self, name: &str) -> Option<String> {
        let asked = self.secrets.get(Caller::of(&Arc::from("test-plugin")), Get { name: name.to_owned(), plugin: None });
        at_once(asked).ok().map(|secret| secret.value)
    }

    pub fn loses_everything(&mut self) {
        self.net.net().open.clear();
        self.crypto.turn_off();
        self.fake = Fake::new().manifest(CARGO).at(self.fake.now()).setting("enabled", true);
        self.open_plugin(None);
        self.fake.emit(LanV1::here(), &here());
    }

    pub fn reopen(&mut self, settings: &[(&str, Value)]) {
        let memory = self.fake.in_memory().cloned();
        let state = self.fake.saved().cloned().unwrap_or_else(|| json!({}));
        let now = self.fake.now();
        self.fake = Fake::new().manifest(CARGO).at(now).setting("enabled", true);
        for (key, value) in settings {
            self.fake = std::mem::take(&mut self.fake).setting(key, value.clone());
        }
        self.crypto.end_run();
        self.open_plugin(Some((state, memory)));
        self.fake.emit(LanV1::here(), &here());
    }

    pub fn desktop_public(&self) -> String {
        b64(&public_of(&self.crypto.all().kept["identity"]))
    }

    pub fn desktop_id(&self) -> String {
        self.fake.plugin().book_id().to_owned()
    }

    pub fn happens(&mut self, happened: &Happened) {
        self.fake.emit(LinksV1::happened(), happened);
    }

    pub fn message(&mut self, link: u64, frame: &Value) {
        self.happens(&Happened::Message { link, text: frame.to_string() });
    }

    pub fn accept(&mut self, from: &str) -> u64 {
        self.last_link += 1;
        let link = self.last_link;
        self.net.net().open.push(link);
        self.happens(&Happened::Accepted { link, from: from.to_owned() });
        link
    }

    pub fn reaches(&mut self, room: &str) -> u64 {
        self.last_link += 1;
        let link = self.last_link;
        self.net.net().open.push(link);
        self.happens(&Happened::Dialed { link, name: room.to_owned() });
        link
    }

    pub fn dialed(&mut self, room: &str) -> u64 {
        let link = self.reaches(room);
        self.message(link, &json!({ "type": "joined" }));
        link
    }

    pub fn beats(&mut self) {
        self.fake.pass(60_000);
        self.fake.emit(TimerV1::due(), &Due { id: "beat".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false });
    }

    pub fn drops(&mut self, link: u64) {
        self.net.net().open.retain(|open| *open != link);
        self.happens(&Happened::Closed { link });
    }

    pub fn sent(&mut self) -> Vec<(u64, Value)> {
        let net = self.net.net();
        let new = net.sent[self.read..].to_vec();
        self.read = net.sent.len();
        new
    }

    pub fn ciphers(&mut self) -> Vec<Value> {
        self.sent().into_iter().map(|(_, frame)| frame).filter(|frame| frame["type"] == "cipher").collect()
    }

    pub fn joins(&mut self, phone: &Phone) -> u64 {
        let link = self.accept("192.168.1.20");
        let room = self.desktop_id();
        self.message(link, &phone.join(&room));
        link
    }

    pub fn greets(&mut self, link: u64, phone: &mut Phone, with: With) -> Result<Value, String> {
        self.sent();
        phone.link = link;
        let hello = phone.hello(&self.desktop_public(), with, self.fake.now());
        self.message(link, &hello);
        let frame = self.ciphers().into_iter().next().ok_or("no answer")?;
        phone.welcomed(&frame)
    }

    pub fn token(&mut self) -> String {
        self.fake.click(&page(), "生成配对二维码");
        self.shown_code()["tk"].as_str().unwrap().to_owned()
    }

    pub fn token_over_relay(&mut self) {
        self.fake.click(&page(), "生成配对二维码");
        self.waits(300);
    }

    pub fn shown_code(&self) -> Value {
        let code = self.fake.plugin().shown_code().expect("a code is shown").to_owned();
        decode_json(code.strip_prefix("fuyu-pair:1:").unwrap()).unwrap()
    }

    pub fn paired(&mut self, phone: &mut Phone) -> u64 {
        let token = self.token();
        let link = self.joins(phone);
        self.greets(link, phone, With::Token(&token)).unwrap();
        self.says_ready(link, phone);
        link
    }

    pub fn says_ready(&mut self, link: u64, phone: &mut Phone) {
        let ready = phone.frame(&json!({ "t": "ready" }));
        self.message(link, &ready);
    }

    pub fn heard(&mut self, phone: &mut Phone) -> Vec<Value> {
        let sent = self.sent();
        let mine = |(link, frame): &&(u64, Value)| {
            *link == phone.link && frame["type"] == "cipher" && frame.get("to").is_none_or(|to| *to == *phone.id)
        };
        let mine: Vec<&(u64, Value)> = sent.iter().filter(mine).collect();
        mine.into_iter().map(|(_, frame)| phone.read(frame)).collect()
    }

    pub fn ask(&mut self, link: u64, phone: &mut Phone, method: &str, params: Value) -> Value {
        self.heard(phone);
        let (id, frame) = phone.request(method, params);
        self.message(link, &frame);
        self.answer(phone, id).unwrap_or_else(|| panic!("no answer to {method}"))
    }

    pub fn answer(&mut self, phone: &mut Phone, id: i64) -> Option<Value> {
        self.heard(phone).into_iter().find(|said| said["t"] == "res" && said["id"] == id)
    }

    pub fn pending(&self, method: &str) -> Vec<(u64, Value)> {
        self.fake.calls().iter().filter(|call| call.method == method).map(|call| (call.id, call.body.clone())).collect()
    }

    pub fn waits(&mut self, millis: u64) {
        let due: Vec<_> = self.pending("wait").into_iter().filter(|(_, body)| body["millis"] == millis).collect();
        assert!(!due.is_empty(), "nothing waits {millis} ms");
        for (id, _) in due {
            self.fake.reply(id, &());
        }
    }

    pub fn closed(&self) -> Vec<(u64, u16, String)> {
        self.net.net().closed.clone()
    }

    pub fn last_closed(&self) -> (u16, String) {
        let closed = self.closed().pop().expect("a link was closed");
        (closed.1, closed.2)
    }
}

pub const PORT_TAKEN: &str = TAKEN;

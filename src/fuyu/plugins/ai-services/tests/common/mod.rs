#![allow(dead_code)]

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use ai_services::AiServices;
use ai_services::choices::Choices;
use fuyu_contracts_plugins::commands::{CommandsV1, FakeCommands, Plugin};
use fuyu_plugin::Runtime;
use fuyu_plugin::api::{Caller, Contract, Failure, Inbound, Outbound, PROTOCOL, Parts, Start, Wire, raw, read_batch};
use fuyu_system_base::blob::{Blob, BlobV1, FakeBlob, Lend};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_legacy::{FakeLegacy, Legacy, LegacyV1};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1, Part, Request, Validators};
use serde::Serialize;
use serde_json::{Value, json};

pub const PLUGIN: &str = "@fuyu/ai-services";
pub const FAKE_KEY: &str = "FAKE-KEY-FOR-TESTS-ONLY";

pub struct Call {
    pub id: u64,
    pub service: String,
    pub method: String,
    pub body: Value,
}

pub struct World {
    pub net: Arc<FakeNet>,
    pub secrets: Arc<FakeSecrets>,
    pub blobs: Arc<FakeBlob>,
    pub commands: Arc<FakeCommands>,
    watches: BTreeMap<String, u64>,
    runtime: Runtime<AiServices>,
    services: BTreeMap<String, Arc<dyn Wire>>,
    inbox: VecDeque<Inbound>,
    next: u64,
    done: BTreeMap<u64, Result<Value, Failure>>,
    parts: Vec<(u64, Value)>,
    pub published: Vec<(String, Value)>,
    pub state: Option<Value>,
    pub waiting: Vec<Call>,
    pub canceled: Vec<u64>,
    pub seen: Vec<String>,
}

fn wire<C: Contract>(api: Arc<C::Api>) -> (String, Arc<dyn Wire>) {
    (C::NAME.to_owned(), C::serve(api))
}

fn installed(plugins: &[(&str, bool)]) -> Vec<Plugin> {
    plugins.iter().map(|(id, on)| Plugin { id: (*id).to_owned(), on: *on, ..Plugin::default() }).collect()
}

impl World {
    pub fn new(choices: Choices) -> Self {
        Self::holding(choices, &["timer/v1"])
    }

    pub fn holding(choices: Choices, held: &[&str]) -> Self {
        Self::starting(json!({ "choices": choices }), held, &[])
    }

    pub fn starting(state: Value, held: &[&str], plugins: &[(&str, bool)]) -> Self {
        Self::starting_with(Some(state), Arc::<FakeLegacy>::default(), Arc::<FakeSecrets>::default(), held, plugins)
    }

    pub fn starting_with(
        state: Option<Value>,
        legacy: Arc<dyn Legacy>,
        secrets: Arc<FakeSecrets>,
        held: &[&str],
        plugins: &[(&str, bool)],
    ) -> Self {
        let (net, blobs) = (Arc::<FakeNet>::default(), Arc::<FakeBlob>::default());
        let commands = Arc::<FakeCommands>::default();
        commands.set_plugins(installed(plugins));
        let all = [
            wire::<CommandsV1>(commands.clone()),
            wire::<LegacyV1>(legacy),
            wire::<NetV1>(net.clone()),
            wire::<SecretsV1>(secrets.clone()),
            wire::<BlobV1>(blobs.clone()),
            wire::<TimerV1>(Arc::<FakeTimer>::default()),
        ];
        let mut world = Self {
            net,
            secrets,
            blobs,
            commands,
            watches: BTreeMap::new(),
            runtime: Runtime::default(),
            services: all.into_iter().filter(|(name, _)| !held.contains(&name.as_str())).collect(),
            inbox: VecDeque::new(),
            next: 1_000_000,
            done: BTreeMap::new(),
            parts: Vec::new(),
            published: Vec::new(),
            state: None,
            waiting: Vec::new(),
            canceled: Vec::new(),
            seen: Vec::new(),
        };
        world.send(Inbound::Start(Box::new(Start {
            id: 1,
            protocol: PROTOCOL,
            memory: None,
            locale: "zh-CN".to_owned(),
            settings: BTreeMap::new(),
            state: state.as_ref().map(|state| raw(state).unwrap()),
            utc_offset_min: 480,
            data_dir: String::new(),
            system: "windows".to_owned(),
        })));
        world.done.remove(&1).unwrap().unwrap();
        world
    }

    pub fn with_key(self, provider: &str) -> Self {
        self.secrets.put(PLUGIN, provider, FAKE_KEY);
        self
    }

    pub fn send(&mut self, message: Inbound) {
        self.inbox.push_back(message);
        for _ in 0..10_000 {
            let Some(message) = self.inbox.pop_front() else { return };
            let batch = serde_json::to_vec(&[message]).unwrap();
            let out = serde_json::to_vec(&self.runtime.turn(read_batch(&batch))).unwrap();
            for message in read_batch::<Outbound>(&out) {
                self.take(message.unwrap());
            }
        }
        panic!("the plugin never comes to rest");
    }

    fn take(&mut self, message: Outbound) {
        let secret = matches!(&message, Outbound::Call { service, method, .. } if (service.as_str(), method.as_str()) == ("secrets/v1", "set"));
        if !secret {
            self.seen.push(serde_json::to_string(&message).unwrap());
        }
        match message {
            Outbound::Done { id, body } => drop(self.done.insert(id, Ok(serde_json::from_str(body.get()).unwrap()))),
            Outbound::Failed { id, failure } => drop(self.done.insert(id, Err(failure))),
            Outbound::Part { id, body } => self.parts.push((id, serde_json::from_str(body.get()).unwrap())),
            Outbound::Publish { service, signal, body, .. } => {
                self.published.push((format!("{service} {signal}"), serde_json::from_str(body.get()).unwrap()));
            }
            Outbound::State { body } => self.state = Some(serde_json::from_str(body.get()).unwrap()),
            Outbound::Watch { id, service, signal, .. } => drop(self.watches.insert(format!("{service} {signal}"), id)),
            Outbound::Cancel { id } => {
                self.waiting.retain(|call| call.id != id);
                self.canceled.push(id);
            }
            Outbound::Call { id, service, method, body, .. } => match self.services.get(&service).cloned() {
                Some(wire) => self.answer(&*wire, id, &method, body.get()),
                None => self.waiting.push(Call { id, service, method, body: serde_json::from_str(body.get()).unwrap() }),
            },
            _ => {}
        }
    }

    fn answer(&mut self, wire: &dyn Wire, id: u64, method: &str, body: &str) {
        let parts = Arc::new(Mutex::new(Vec::new()));
        let keep = Arc::clone(&parts);
        let out = Parts::new(Arc::new(move |part| keep.lock().unwrap().push(part)));
        let caller = Caller::of(&Arc::from(PLUGIN));
        let mut future = wire.call(caller, method, body.as_bytes().to_vec(), out);
        let Poll::Ready(result) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) else { panic!("{method} waits") };
        for part in parts.lock().unwrap().drain(..) {
            self.inbox.push_back(Inbound::Part { id, body: raw(&serde_json::from_slice::<Value>(&part).unwrap()).unwrap() });
        }
        self.inbox.push_back(match result {
            Ok(body) => Inbound::Done { id, body: raw(&serde_json::from_slice::<Value>(&body).unwrap()).unwrap() },
            Err(failure) => Inbound::Failed { id, failure },
        });
    }

    pub fn lend(&self, from: &str, blob: u64) {
        let mut lending = self.blobs.lend(Caller::of(&Arc::from(from)), Lend { id: blob, plugin: PLUGIN.to_owned(), seconds: 300 });
        assert_eq!(lending.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(())));
    }

    pub fn plugins_changed(&mut self, plugins: &[(&str, bool)]) {
        self.commands.set_plugins(installed(plugins));
        let watch = self.watches["commands/v1 changed"];
        self.send(Inbound::Signal { watch, seq: 0, body: raw(&()).unwrap() });
    }

    pub fn begin(&mut self, from: &str, service: &str, method: &str, request: &impl Serialize) -> u64 {
        self.next += 1;
        let id = self.next;
        let caller = vec![from.to_owned()];
        self.send(Inbound::Call { id, service: service.to_owned(), method: method.to_owned(), body: raw(request).unwrap(), caller });
        id
    }

    pub fn call(&mut self, service: &str, method: &str, request: &impl Serialize) -> Result<Value, Failure> {
        self.call_as("@someone/else", service, method, request)
    }

    pub fn call_as(&mut self, from: &str, service: &str, method: &str, request: &impl Serialize) -> Result<Value, Failure> {
        let id = self.begin(from, service, method, request);
        self.result(id).unwrap_or_else(|| panic!("{service} {method} did not answer"))
    }

    pub fn result(&mut self, id: u64) -> Option<Result<Value, Failure>> {
        self.done.remove(&id)
    }

    pub fn code(&mut self, service: &str, method: &str, request: &impl Serialize) -> String {
        self.call(service, method, request).unwrap_err().code
    }

    pub fn pieces(&self) -> Vec<Value> {
        self.parts.iter().map(|(_, part)| part.clone()).collect()
    }

    pub fn words(&self) -> String {
        self.parts.iter().filter_map(|(_, part)| part["text"].as_str()).collect()
    }

    pub fn held(&self, service: &str) -> u64 {
        self.waiting.iter().find(|call| call.service == service).unwrap_or_else(|| panic!("no call of {service} waits")).id
    }

    pub fn part(&mut self, id: u64, chunk: &Chunk) {
        self.send(Inbound::Part { id, body: raw(chunk).unwrap() });
    }

    pub fn finish(&mut self, id: u64) {
        self.waiting.retain(|call| call.id != id);
        self.send(Inbound::Done { id, body: raw(&()).unwrap() });
    }

    pub fn fail(&mut self, id: u64, code: &str) {
        self.waiting.retain(|call| call.id != id);
        self.send(Inbound::Failed { id, failure: Failure::new(code, "what the network said") });
    }

    pub fn reply(&self, status: u16, body: &str) {
        self.net.answer(vec![head(status, "application/json"), Chunk::Text { text: body.to_owned() }]);
    }

    pub fn said(&self, text: &str) {
        self.reply(200, &completion(text));
    }

    pub fn streams(&self, lines: &[&str]) {
        let mut chunks = vec![head(200, "text/event-stream; charset=utf-8")];
        chunks.extend(lines.iter().map(|line| Chunk::Line { line: (*line).to_owned() }));
        self.net.answer(chunks);
    }

    pub fn asked(&self) -> Request {
        self.net.asked().pop().expect("nothing was sent")
    }
}

pub fn head(status: u16, kind: &str) -> Chunk {
    Chunk::Head {
        status,
        url: String::new(),
        headers: vec![("Content-Type".to_owned(), kind.to_owned())],
        not_modified: false,
        validators: Validators::default(),
    }
}

pub fn line(text: &str) -> String {
    format!("data: {}", json!({ "choices": [{ "delta": { "content": text }, "finish_reason": null }] }))
}

pub fn completion(text: &str) -> String {
    json!({ "choices": [{ "finish_reason": "stop", "message": { "content": text } }] }).to_string()
}

pub fn key_of(request: &Request) -> Option<(&str, &str)> {
    assert!(!request.headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("authorization")));
    let [key] = request.secret_headers.as_slice() else {
        assert!(request.secret_headers.is_empty());
        return None;
    };
    assert_eq!((key.name.as_str(), key.prefix.as_str()), ("authorization", "Bearer "));
    Some((&key.secret, &key.host))
}

pub fn sent(request: &Request) -> Value {
    let whole: String = request
        .body
        .iter()
        .map(|part| match part {
            Part::Text { text } => text.clone(),
            Part::Blob { id, base64: true } => format!("<{id}>"),
            other => panic!("{other:?}"),
        })
        .collect();
    serde_json::from_str(&whole).expect("the body is JSON")
}

pub fn using(provider: &str, model: &str) -> Choices {
    let mut choices = Choices::default();
    choices.choose(provider);
    choices.set_model(provider, model);
    choices
}

pub fn custom(address: &str) -> Choices {
    let mut choices = using("custom", "model-a");
    choices.custom_base_url = address.to_owned();
    choices
}

#![allow(dead_code)]

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use agents::Agents;
use fuyu_contracts_agents::Session;
use fuyu_contracts_agents::Status;
use fuyu_contracts_agents::jump::{FakeTerminals, TerminalsV1};
use fuyu_contracts_plugins::commands::{CommandsV1, FakeCommands, Plugin as Installed};
use fuyu_contracts_plugins::own_settings::{FakeOwnSettings, OwnSettingsV1};
use fuyu_contracts_search::source::{FakeSources, Run, SearchSourceV1};
use fuyu_plugin::Runtime;
use fuyu_plugin::api::{
    Caller, Click, Closed, Contract, Failure, Frame, Inbound, Outbound, Parts, Point, Start, Surface,
    UserAct, Wire, raw, read_batch,
};
use fuyu_plugin::view::{Action, Node, check};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::process::{FakeProcess, ProcessV1};
use fuyu_system_relay::{FakeRelay, RelayV1};
use serde::Serialize;
use serde_json::Value;

pub const CLAUDE: &str = "@fuyu/agent-claude";
pub const CODEX: &str = "@fuyu/agent-codex";
pub const PHONE: &str = "@fuyu/mobile-bridge";
pub const NOW: u64 = 1_800_000_000_000;

pub fn session(agent: &str, id: &str, status: Status, updated_ms: u64) -> Session {
    Session::new(id.into())
        .with_agent(agent.into())
        .with_title(format!("task {id}"))
        .with_folder(format!("E:\\work\\{id}"))
        .with_status(status)
        .with_started_ms(updated_ms.saturating_sub(1_000))
        .with_updated_ms(updated_ms)
}

fn wire<C: Contract>(api: Arc<C::Api>) -> (String, Arc<dyn Wire>) {
    (C::NAME.to_owned(), C::serve(api))
}

pub struct Call {
    pub id: u64,
    pub service: String,
    pub method: String,
}

#[derive(Default)]
pub struct Set {
    pub state: Option<Value>,
    pub settings: BTreeMap<String, Value>,
    pub held: Vec<&'static str>,
    pub terminals: Arc<FakeTerminals>,
    pub search: Arc<FakeSources>,
    pub commands: Arc<FakeCommands>,
    pub relay: Arc<FakeRelay>,
    pub fs: Arc<FakeFs>,
    pub process: Arc<FakeProcess>,
    pub old: Option<(Arc<FakeLegacy>, Arc<FakeOwnSettings>)>,
}

pub struct World {
    pub fs: Arc<FakeFs>,
    pub process: Arc<FakeProcess>,
    pub relay: Arc<FakeRelay>,
    pub terminals: Arc<FakeTerminals>,
    pub search: Arc<FakeSources>,
    pub commands: Arc<FakeCommands>,
    runtime: Runtime<Agents>,
    services: BTreeMap<String, Arc<dyn Wire>>,
    watches: BTreeMap<u64, String>,
    inbox: VecDeque<Inbound>,
    next: u64,
    done: BTreeMap<u64, Result<Value, Failure>>,
    pub published: Vec<Vec<Session>>,
    pub news: Vec<(String, Value)>,
    pub wanted: usize,
    pub called: Vec<String>,
    pub waiting: Vec<Call>,
    pub state: Option<Value>,
    pub banners: BTreeMap<String, Value>,
    clicks: BTreeMap<u64, Click>,
}

pub fn installed(ids: &[(&str, bool)]) -> Vec<Installed> {
    ids.iter()
        .map(|(id, on)| Installed::new().with_id((*id).into()).with_title((*id).into()).with_on(*on))
        .collect()
}

impl World {
    pub fn new() -> Self {
        let set = Set::default();
        set.commands.set_plugins(installed(&[
            (agents::PLUGIN_ID, true),
            (CLAUDE, true),
            (CODEX, true),
        ]));
        Self::start(set)
    }

    pub fn start(set: Set) -> Self {
        let all = [
            wire::<TerminalsV1>(set.terminals.clone()),
            wire::<SearchSourceV1>(set.search.clone()),
            wire::<CommandsV1>(set.commands.clone()),
            wire::<RelayV1>(set.relay.clone()),
            wire::<FsV1>(set.fs.clone()),
            wire::<ProcessV1>(set.process.clone()),
        ];
        let mut all = Vec::from(all);
        if let Some((legacy, own)) = set.old {
            all.push(wire::<LegacyV1>(legacy));
            all.push(wire::<OwnSettingsV1>(own));
        }
        let mut runtime = Runtime::<Agents>::default();
        runtime.set_clock(NOW);
        let mut world = Self {
            terminals: set.terminals,
            search: set.search,
            commands: set.commands,
            relay: set.relay,
            fs: set.fs,
            process: set.process,
            runtime,
            services: all
                .into_iter()
                .filter(|(name, _)| !set.held.contains(&name.as_str()))
                .collect(),
            watches: BTreeMap::new(),
            inbox: VecDeque::new(),
            next: 1_000_000,
            done: BTreeMap::new(),
            published: Vec::new(),
            news: Vec::new(),
            wanted: 0,
            called: Vec::new(),
            waiting: Vec::new(),
            state: set.state.clone(),
            banners: BTreeMap::new(),
            clicks: BTreeMap::new(),
        };
        world.send(Inbound::Start(Box::new(Start::new(1)
            .with_memory(None)
            .with_locale("zh-CN".to_owned())
            .with_settings(set.settings)
            .with_state(set.state.map(|state| raw(&state).unwrap()))
            .with_utc_offset_min(480)
            .with_data_dir(String::new())
            .with_system("windows".to_owned()))));
        world.done.remove(&1).unwrap().unwrap();
        world
    }

    pub fn send(&mut self, message: Inbound) {
        self.inbox.push_back(message);
        for _ in 0..1_000 {
            let Some(message) = self.inbox.pop_front() else {
                return;
            };
            let batch = serde_json::to_vec(&[message]).unwrap();
            let out = serde_json::to_vec(&self.runtime.turn(read_batch(&batch))).unwrap();
            for message in read_batch::<Outbound>(&out) {
                self.take(message.unwrap());
            }
        }
        panic!("the plugin never comes to rest");
    }

    fn take(&mut self, message: Outbound) {
        match message {
            Outbound::Done { id, body } => drop(
                self.done
                    .insert(id, Ok(serde_json::from_str(body.get()).unwrap())),
            ),
            Outbound::Failed { id, failure } => drop(self.done.insert(id, Err(failure))),
            Outbound::Publish { signal, .. } if signal == "wanted" => self.wanted += 1,
            Outbound::Publish { signal, body, .. } if signal == "sessions" => self
                .published
                .push(serde_json::from_str(body.get()).unwrap()),
            Outbound::Publish { signal, body, .. } => self
                .news
                .push((signal, serde_json::from_str(body.get()).unwrap())),
            Outbound::State { body } => {
                self.state = Some(serde_json::from_str(body.get()).unwrap())
            }
            Outbound::Put { surface, content } if surface.point == Point::Banner => {
                self.banners.insert(surface.id, serde_json::from_str(content.get()).unwrap());
            }
            Outbound::Remove { surface } if surface.point == Point::Banner => {
                self.banners.remove(&surface.id);
            }
            Outbound::Watch {
                id,
                service,
                signal,
                ..
            } => drop(self.watches.insert(id, format!("{service} {signal}"))),
            Outbound::Call {
                id,
                service,
                method,
                body,
                during,
                ..
            } => {
                self.called.push(format!("{service} {method}"));
                match self.services.get(&service).cloned() {
                    Some(wire) => self.answer(&*wire, id, &method, body.get(), during),
                    None => self.waiting.push(Call {
                        id,
                        service,
                        method,
                    }),
                }
            }
            _ => {}
        }
    }

    fn answer(&mut self, wire: &dyn Wire, id: u64, method: &str, body: &str, during: Option<u64>) {
        let click = during.and_then(|seq| self.clicks.get(&seq).cloned());
        let caller = Caller::of(&Arc::from(agents::PLUGIN_ID)).with_click(click);
        let mut future = wire.call(caller, method, body.as_bytes().to_vec(), Parts::default());
        let Poll::Ready(result) = future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        else {
            panic!("{method} waits")
        };
        self.inbox.push_back(match result {
            Ok(body) => Inbound::Done {
                id,
                body: raw(&serde_json::from_slice::<Value>(&body).unwrap()).unwrap(),
            },
            Err(failure) => Inbound::Failed { id, failure },
        });
    }

    pub fn call_from(
        &mut self,
        caller: &[&str],
        service: &str,
        method: &str,
        request: &impl Serialize,
    ) -> Result<Value, Failure> {
        self.relay.set_phone(caller == [PHONE]);
        self.next += 1;
        let id = self.next;
        let caller = caller.iter().map(|one| (*one).to_owned()).collect();
        self.send(Inbound::Call {
            id,
            service: service.to_owned(),
            method: method.to_owned(),
            body: raw(request).unwrap(),
            caller,
        });
        self.done
            .remove(&id)
            .unwrap_or_else(|| panic!("{service} {method} did not answer"))
    }

    pub fn begin(&mut self, caller: &str, service: &str, method: &str, request: &impl Serialize) -> u64 {
        self.relay.set_phone(caller == PHONE);
        self.next += 1;
        let id = self.next;
        self.send(Inbound::Call {
            id,
            service: service.to_owned(),
            method: method.to_owned(),
            body: raw(request).unwrap(),
            caller: vec![caller.to_owned()],
        });
        id
    }

    pub fn ended(&mut self, id: u64) -> Option<Result<Value, Failure>> {
        self.done.remove(&id)
    }

    pub fn begin_put(&mut self, plugin: &str, sessions: &[Session]) -> u64 {
        self.next += 1;
        let id = self.next;
        self.send(Inbound::Call {
            id,
            service: "agents.harness/v1".to_owned(),
            method: "put".to_owned(),
            body: raw(&fuyu_contracts_agents::harness::Put::from(sessions.to_vec())).unwrap(),
            caller: vec![plugin.to_owned()],
        });
        id
    }

    pub fn answer_vouch(&mut self, may: bool) {
        let asked = self.waiting.iter().position(|call| call.method == "vouch");
        let id = self.waiting.remove(asked.expect("no vouch waits")).id;
        self.send(Inbound::Done {
            id,
            body: raw(&may).unwrap(),
        });
    }

    pub fn put(&mut self, plugin: &str, sessions: Vec<Session>) {
        self.call_from(&[plugin], "agents.harness/v1", "put", &fuyu_contracts_agents::harness::Put::from(sessions))
            .unwrap();
    }

    pub fn sessions(&mut self) -> Vec<Session> {
        let listed = self
            .call_from(&["@someone/else"], "agents/v1", "sessions", &())
            .unwrap();
        serde_json::from_value(listed).unwrap()
    }

    pub fn ids(&mut self) -> Vec<String> {
        self.sessions()
            .into_iter()
            .map(|session| session.id)
            .collect()
    }

    pub fn emit(&mut self, signal: &str, value: &impl Serialize) {
        let watches: Vec<u64> = self
            .watches
            .iter()
            .filter(|(_, name)| *name == signal)
            .map(|(id, _)| *id)
            .collect();
        assert!(!watches.is_empty(), "nothing watches {signal}");
        for watch in watches {
            self.next += 1;
            self.send(Inbound::Signal {
                watch,
                seq: self.next,
                body: raw(value).unwrap(),
            });
        }
    }

    pub fn pick(&mut self, item: &str) {
        let run = Run::new()
            .with_run(7)
            .with_plugin(agents::PLUGIN_ID.into())
            .with_source(agents::SOURCE.into())
            .with_item(item.into());
        self.emit("search.source/v1 run", &run);
    }

    pub fn act(&mut self, act: &agents::Act) {
        self.next += 1;
        let act = UserAct::new(Action::of(act));
        self.send(Inbound::Act {
            seq: self.next,
            surface: Surface::page("main"),
            act,
        });
    }

    pub fn act_with(&mut self, act: &agents::Act, value: Value) {
        self.next += 1;
        let act = UserAct::new(Action::of(act)).with_value(Some(value));
        self.send(Inbound::Act {
            seq: self.next,
            surface: Surface::page("main"),
            act,
        });
    }

    pub fn act_on_row(&mut self, act: &agents::Act, row: &str) {
        self.next += 1;
        let act = UserAct::new(Action::of(act)).with_row(Some(row.to_owned()));
        self.send(Inbound::Act {
            seq: self.next,
            surface: Surface::page("main"),
            act,
        });
    }

    pub fn command(&mut self, command: &str) {
        self.next += 1;
        let id = self.next;
        self.send(Inbound::Command {
            id,
            command: command.to_owned(),
            input: None,
        });
        self.done.remove(&id);
    }

    pub fn page(&mut self) -> String {
        self.next += 1;
        let id = self.next;
        self.send(Inbound::Render {
            id,
            surface: Surface::page("main"),
            frame: Frame::new(640, 360, true),
        });
        let tree = self.done.remove(&id).expect("no page").expect("page");
        let node: Node = serde_json::from_value(tree.clone()).expect("a node");
        if let Err(broken) = check(&node) {
            panic!("{broken}");
        }
        tree.to_string()
    }

    pub fn show(&mut self, visible: bool) {
        self.send(Inbound::Visible {
            surface: Surface::page("main"),
            visible,
        });
    }

    pub fn tree(&mut self, surface: Surface) -> Value {
        self.next += 1;
        let id = self.next;
        self.send(Inbound::Render { id, surface, frame: Frame::new(640, 360, true) });
        let tree = self.done.remove(&id).expect("no tree").expect("tree");
        let node: Node = serde_json::from_value(tree.clone()).expect("a node");
        if let Err(broken) = check(&node) {
            panic!("{broken}");
        }
        tree
    }

    pub fn press(&mut self, surface: Surface, tree: &Value, label: &str) {
        let button = buttons(tree).into_iter().find(|one| one["label"] == label);
        let button = button.unwrap_or_else(|| panic!("no button {label} in {tree}"));
        assert!(button["disabled"] != true, "{label} is disabled");
        self.next += 1;
        let seq = self.next;
        if let Some(seal) = button["seal"].as_str().filter(|seal| !seal.is_empty()) {
            self.clicks.insert(seq, Click::new(seal));
        }
        let act = UserAct::new(serde_json::from_value(button["on"].clone()).expect("action"));
        self.send(Inbound::Act { seq, surface, act });
    }

    pub fn type_into(&mut self, surface: Surface, tree: &Value, key: &str, text: &str) {
        let input = maps(tree).into_iter().find(|one| one["key"] == key && one.get("on").is_some());
        let input = input.unwrap_or_else(|| panic!("no input {key} in {tree}"));
        self.next += 1;
        let act = UserAct::new(serde_json::from_value(input["on"].clone()).expect("action"));
        self.send(Inbound::Act { seq: self.next, surface, act: act.with_value(Some(text.into())) });
    }

    pub fn close_banner(&mut self, id: &str, why: Closed) {
        self.banners.remove(id);
        self.send(Inbound::Closed { surface: Surface::new(Point::Banner, id), why });
    }

    pub fn told(&mut self, signal: &str) -> Vec<Value> {
        let (found, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.news).into_iter().partition(|(name, _)| name == signal);
        self.news = rest;
        found.into_iter().map(|(_, body)| body).collect()
    }

    pub fn plugin(&self) -> &Agents {
        self.runtime.plugin()
    }

    pub fn set_clock(&mut self, now: u64) {
        self.runtime.set_clock(now);
    }
}

pub fn maps(tree: &Value) -> Vec<&Value> {
    let mut found = Vec::new();
    let mut left = vec![tree];
    while let Some(value) = left.pop() {
        match value {
            Value::Object(map) => {
                found.push(value);
                left.extend(map.values().rev());
            }
            Value::Array(items) => left.extend(items.iter().rev()),
            _ => {}
        }
    }
    found
}

pub fn buttons(tree: &Value) -> Vec<&Value> {
    maps(tree).into_iter().filter(|one| one.get("label").is_some() && one.get("on").is_some()).collect()
}

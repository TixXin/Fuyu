use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use fuyu_contracts_media::lyrics::Lookup;
use fuyu_contracts_media::lyrics_source::{Answer, Asked, Format, MAX_BYTES, MAX_SOURCES, Put, Text};
use fuyu_plugin::Runtime;
use fuyu_plugin::api::{Caller, Contract, Failure, Inbound, Outbound, PROTOCOL, Parts, Start, Wire, raw, read_batch};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_data::text::TextV1;
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_system_net::net::NetV1;
use lyrics::Lyrics;
use serde::Serialize;
use serde_json::{Value, json};

use crate::desk::{Web, playing, song};
use crate::samples::LINES;
use crate::simple::{SHOWN, Table, WRITTEN};

const LOOKUP: &str = "lyrics/v1";
const SOURCES: &str = "lyrics.source/v1";
const ADDER: &str = "@someone/songs";

struct World {
    runtime: Runtime<Lyrics>,
    services: BTreeMap<String, Arc<dyn Wire>>,
    web: Arc<Web>,
    fs: Arc<FakeFs>,
    inbox: VecDeque<Inbound>,
    watches: BTreeMap<String, u64>,
    waiting: Vec<u64>,
    done: BTreeMap<u64, Result<Value, Failure>>,
    published: Vec<(String, Value)>,
    state: Option<Value>,
    next: u64,
}

fn wire<C: Contract>(api: Arc<C::Api>) -> (String, Arc<dyn Wire>) {
    (C::NAME.to_owned(), C::serve(api))
}

impl World {
    fn new(settings: Value, state: Option<&Value>) -> Self {
        let (web, fs) = (Arc::new(Web::default()), Arc::new(FakeFs::default()));
        let services = [
            wire::<NetV1>(web.clone()),
            wire::<FsV1>(fs.clone()),
            wire::<SecretsV1>(Arc::new(FakeSecrets::default())),
            wire::<TextV1>(Arc::new(Table::default())),
            wire::<LegacyV1>(Arc::new(FakeLegacy::default())),
        ];
        let mut world = Self {
            runtime: Runtime::default(),
            services: BTreeMap::from(services),
            web,
            fs,
            inbox: VecDeque::new(),
            watches: BTreeMap::new(),
            waiting: Vec::new(),
            done: BTreeMap::new(),
            published: Vec::new(),
            state: None,
            next: 1_000_000,
        };
        world.send(Inbound::Start(Box::new(Start {
            id: 1,
            protocol: PROTOCOL,
            memory: None,
            locale: "zh-CN".into(),
            settings: serde_json::from_value(settings).unwrap(),
            state: state.map(|state| raw(state).unwrap()),
            utc_offset_min: 480,
            data_dir: String::new(),
            system: "windows".into(),
        })));
        world.done.remove(&1).unwrap().unwrap();
        world
    }

    fn online() -> Self {
        Self::new(json!({ "lyricsOnline": true, "lyricsChinese": "off" }), None)
    }

    fn send(&mut self, message: Inbound) {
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
        match message {
            Outbound::Done { id, body } => drop(self.done.insert(id, Ok(serde_json::from_str(body.get()).unwrap()))),
            Outbound::Failed { id, failure } => drop(self.done.insert(id, Err(failure))),
            Outbound::Publish { service, signal, body, .. } => {
                self.published.push((format!("{service} {signal}"), serde_json::from_str(body.get()).unwrap()));
            }
            Outbound::State { body } => self.state = Some(serde_json::from_str(body.get()).unwrap()),
            Outbound::Watch { id, service, .. } => drop(self.watches.insert(service, id)),
            Outbound::Cancel { id } => self.waiting.retain(|wait| *wait != id),
            Outbound::Call { id, service, method, body, .. } => match self.services.get(&service).cloned() {
                Some(wire) => self.answer(&*wire, id, &method, body.get()),
                None => self.waiting.push(id),
            },
            _ => {}
        }
    }

    fn answer(&mut self, wire: &dyn Wire, id: u64, method: &str, body: &str) {
        let parts = Arc::new(Mutex::new(Vec::new()));
        let keep = Arc::clone(&parts);
        let out = Parts::new(Arc::new(move |part| keep.lock().unwrap().push(part)));
        let mut future = wire.call(Caller::of(&Arc::from("@fuyu/lyrics")), method, body.as_bytes().to_vec(), out);
        let Poll::Ready(result) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) else { panic!("{method} waits") };
        let value = |bytes: &[u8]| raw(&serde_json::from_slice::<Value>(bytes).unwrap()).unwrap();
        for part in parts.lock().unwrap().drain(..) {
            self.inbox.push_back(Inbound::Part { id, body: value(&part) });
        }
        self.inbox.push_back(match result {
            Ok(body) => Inbound::Done { id, body: value(&body) },
            Err(failure) => Inbound::Failed { id, failure },
        });
    }

    fn begin(&mut self, from: &str, service: &str, method: &str, request: &impl Serialize) -> u64 {
        self.next += 1;
        let call = Inbound::Call {
            id: self.next,
            service: service.into(),
            method: method.into(),
            body: raw(request).unwrap(),
            caller: vec![from.to_owned()],
        };
        self.send(call);
        self.next
    }

    fn call(&mut self, from: &str, service: &str, method: &str, request: &impl Serialize) -> Result<Value, Failure> {
        let id = self.begin(from, service, method, request);
        self.done.remove(&id).unwrap_or_else(|| panic!("{method} did not answer"))
    }

    fn lookup(&mut self, offline: bool) -> Result<Value, Failure> {
        self.call("@someone/else", LOOKUP, "lookup", &Lookup { song: song("渡口", "阿禾"), offline, ..Lookup::default() })
    }

    fn put(&mut self, from: &str, id: &str, first: bool) -> Result<Value, Failure> {
        self.call(from, SOURCES, "put", &Put { id: id.into(), name: format!("来源 {id}"), first })
    }

    fn asked(&self) -> Vec<Asked> {
        let asked = self.published.iter().filter(|(name, _)| name == "lyrics.source/v1 asked");
        asked.map(|(_, body)| serde_json::from_value(body.clone()).unwrap()).collect()
    }

    fn nows(&self) -> Vec<Value> {
        self.published.iter().filter(|(name, _)| name == "lyrics/v1 now").map(|(_, body)| body.clone()).collect()
    }

    fn play(&mut self, title: &str) {
        let watch = self.watches["media/v1"];
        self.send(Inbound::Signal { watch, seq: 0, body: raw(&playing(song(title, "阿禾"), 0)).unwrap() });
    }
}

fn found(text: &str) -> Option<Text> {
    Some(Text { format: Format::Lrc, text: text.into(), translation: String::new() })
}

#[test]
fn other_plugins_can_look_up_lyrics() {
    let mut world = World::online();
    world.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": LINES }));
    let words = world.lookup(false).unwrap();
    assert_eq!(
        (&words["source"], &words["lines"][0]["text"], &words["lines"][0]["fromMs"]),
        (&json!("lrclib"), &json!("灯塔数着夜里的船"), &json!(10_000))
    );
    assert_eq!(world.lookup(true).unwrap(), words, "offline reads what was kept");
    assert_eq!(world.web.asked().len(), 1);
    assert!(world.nows().is_empty(), "looking something up does not change the song that plays");
}

#[test]
fn other_plugins_get_simplified_words_too() {
    let mut world = World::online();
    world.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": format!("[00:10.00]{WRITTEN}\n") }));
    world.web.route("lrclib.net/api/search", 404, "");
    assert_eq!(world.lookup(false).unwrap()["lines"][0]["text"], SHOWN);
    world.play("渡口");
    assert_eq!(world.nows().last().unwrap()["lines"][0]["text"], SHOWN);
}

#[test]
fn a_lookup_tells_none_from_a_failure_and_stays_offline_when_told() {
    let mut world = World::online();
    assert_eq!(world.lookup(true), Ok(Value::Null));
    assert!(world.web.asked().is_empty());
    assert_eq!(world.lookup(false).unwrap_err().code, "unreachable");
    world.web.route("lrclib.net", 404, "");
    assert_eq!(world.lookup(false), Ok(Value::Null));
    world.fs.put("D:/L/渡口.lrc", LINES);
    let mut local = World::new(json!({ "lyricsFolder": "D:/L", "lyricsOnline": false }), None);
    local.fs.put("D:/L/渡口.lrc", LINES);
    assert_eq!(local.lookup(true).unwrap()["source"], "local");
}

#[test]
fn the_sources_are_listed_in_the_order_they_are_asked() {
    let mut world = World::online();
    world.put(ADDER, "late", false).unwrap();
    world.put(ADDER, "early", true).unwrap();
    let sources = world.call("@someone/else", LOOKUP, "sources", &()).unwrap();
    let ids: Vec<&str> = sources.as_array().unwrap().iter().map(|source| source["id"].as_str().unwrap()).collect();
    let expected =
        ["@someone/songs/early", "local", "kugou-local", "apple-music", "kugou", "qq", "netease", "lrclib", "@someone/songs/late"];
    assert_eq!(ids, expected);
    let on: Vec<bool> = sources.as_array().unwrap().iter().map(|source| source["on"].as_bool().unwrap()).collect();
    assert_eq!(on, [true, false, false, false, false, false, false, true, true]);
    assert_eq!(sources[0]["name"], "来源 early");
}

#[test]
fn the_words_of_the_playing_song_are_published() {
    let mut world = World::online();
    world.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": LINES }));
    world.play("渡口");
    assert_eq!(world.nows().len(), 1);
    assert_eq!(world.nows()[0]["lines"].as_array().unwrap().len(), 3);
    world.web.route("lrclib.net", 404, "");
    world.web.route("lrclib.net/api/get", 404, "");
    world.play("纸船");
    assert_eq!(world.nows()[1..], [Value::Null]);
}

#[test]
fn a_source_put_first_is_asked_before_the_built_in_ones() {
    let mut world = World::online();
    world.put(ADDER, "early", true).unwrap();
    let id = world.begin("@someone/else", LOOKUP, "lookup", &Lookup { song: song("渡口", "阿禾"), ..Lookup::default() });
    let asked = world.asked();
    assert_eq!((asked[0].plugin.as_str(), asked[0].id.as_str(), asked[0].song.title.as_str()), (ADDER, "early", "渡口"));
    assert!(world.web.asked().is_empty());
    let answer = Answer { ask: asked[0].ask, found: found(LINES) };
    world.call("@bad/guy", SOURCES, "answer", &answer).unwrap();
    assert!(!world.done.contains_key(&id), "only the plugin that was asked may answer");
    world.call(ADDER, SOURCES, "answer", &answer).unwrap();
    assert_eq!(world.done.remove(&id).unwrap().unwrap()["source"], "@someone/songs/early");
    assert!(world.waiting.is_empty(), "the wait is given up");
    world.call(ADDER, SOURCES, "answer", &answer).unwrap();
}

#[test]
fn a_source_put_last_is_asked_when_the_others_have_nothing() {
    let mut world = World::online();
    world.put(ADDER, "late", false).unwrap();
    world.web.route("lrclib.net", 404, "");
    let id = world.begin("@someone/else", LOOKUP, "lookup", &Lookup { song: song("渡口", "阿禾"), ..Lookup::default() });
    assert!(!world.web.asked().is_empty());
    let ask = world.asked()[0].ask;
    world.call(ADDER, SOURCES, "answer", &Answer { ask, found: None }).unwrap();
    assert_eq!(world.done.remove(&id), Some(Ok(Value::Null)));
}

#[test]
fn a_silent_source_is_dropped_after_three_questions() {
    let mut world = World::online();
    world.web.route("lrclib.net", 404, "");
    world.put(ADDER, "quiet", true).unwrap();
    assert_eq!(world.state.as_ref().unwrap()["sources"][0]["id"], "quiet");
    for _ in 0..3 {
        let id = world.begin("@someone/else", LOOKUP, "lookup", &Lookup { song: song("渡口", "阿禾"), ..Lookup::default() });
        let wait = world.waiting.pop().unwrap();
        world.send(Inbound::Done { id: wait, body: raw(&()).unwrap() });
        assert_eq!(world.done.remove(&id).unwrap().unwrap_err().code, "unreachable");
    }
    assert_eq!(world.lookup(false), Ok(Value::Null));
    assert_eq!((world.asked().len(), &world.state.as_ref().unwrap()["sources"]), (3, &json!([])));
}

#[test]
fn sources_are_checked_bounded_and_remembered() {
    let mut world = World::online();
    for bad in ["", "Upper", "with space", &"x".repeat(64)] {
        assert_eq!(world.put(ADDER, bad, false).unwrap_err().code, Failure::BAD_PARAMS, "{bad}");
    }
    for n in 0..MAX_SOURCES {
        world.put(ADDER, &format!("s{n}"), false).unwrap();
    }
    assert_eq!(world.put(ADDER, "more", false).unwrap_err().code, "busy");
    world.put(ADDER, "s0", true).unwrap();
    let long = Answer { ask: 1, found: found(&"x".repeat(MAX_BYTES + 1)) };
    assert_eq!(world.call(ADDER, SOURCES, "answer", &long).unwrap_err().code, Failure::BAD_PARAMS);
    assert_eq!(world.call("@bad/guy", SOURCES, "remove", &json!({ "id": "s1" })), Ok(json!(false)));
    assert_eq!(world.call(ADDER, SOURCES, "remove", &json!({ "id": "s1" })), Ok(json!(true)));
    let state = world.state.clone().unwrap();
    let mut again = World::new(json!({}), Some(&state));
    let sources = again.call("@someone/else", LOOKUP, "sources", &()).unwrap();
    assert_eq!(sources.as_array().unwrap().len(), 7 + MAX_SOURCES - 1);
    assert_eq!(sources[0]["id"], "@someone/songs/s0");
}

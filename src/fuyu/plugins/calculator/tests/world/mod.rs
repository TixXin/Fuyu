#![allow(dead_code)]

use std::sync::Arc;

use calculator::model::{PAGE, PLUGIN_ID, Tab};
use calculator::source::SOURCE;
use calculator::{Act, Calculator};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_search::source::{Asked, FakeSources, Look, Run, SearchSourceV1, Who};
use fuyu_plugin::api::UserAct;
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Action, Input};
use fuyu_plugin::{Node, Surface};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_input::clipboard::{ClipboardV1, Data, FakeClipboard};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1, Validators};
use serde_json::json;

pub const CARGO: &str = include_str!("../../Cargo.toml");

pub fn page() -> Surface {
    Surface::page(PAGE)
}

pub fn ok_chunks(text: impl Into<String>) -> Vec<Chunk> {
    let body = text.into();
    let len = body.len() as u64;
    vec![
        Chunk::Head {
            status: 200,
            url: String::new(),
            headers: Vec::new(),
            not_modified: false,
            validators: Validators::default(),
        },
        Chunk::Text { text: body },
        Chunk::End { bytes: len },
    ]
}

pub fn status_chunks(status: u16) -> Vec<Chunk> {
    vec![
        Chunk::Head {
            status,
            url: String::new(),
            headers: Vec::new(),
            not_modified: false,
            validators: Validators::default(),
        },
        Chunk::End { bytes: 0 },
    ]
}

pub struct World {
    pub island: Arc<FakeIsland>,
    pub search: Arc<FakeSources>,
    pub clip: Arc<FakeClipboard>,
    pub net: Arc<FakeNet>,
    pub timer: Arc<FakeTimer>,
}

impl World {
    pub fn new() -> Self {
        Self {
            island: Arc::new(FakeIsland::default()),
            search: Arc::new(FakeSources::default()),
            clip: Arc::new(FakeClipboard::default()),
            net: Arc::new(FakeNet::default()),
            timer: Arc::new(FakeTimer::default()),
        }
    }

    pub fn fake(&self) -> Fake<Calculator> {
        self.offline().serve::<ClipboardV1>(self.clip.clone()).serve::<NetV1>(self.net.clone())
    }

    pub fn offline(&self) -> Fake<Calculator> {
        Fake::<Calculator>::new()
            .manifest(CARGO)
            .serve::<IslandV1>(self.island.clone())
            .serve::<SearchSourceV1>(self.search.clone())
            .serve::<TimerV1>(self.timer.clone())
    }

    pub fn rates(&self, rates: serde_json::Value) {
        let body = json!({ "result": "success", "time_last_update_unix": 1_800_000_000, "rates": rates });
        self.net.answer(ok_chunks(body.to_string()));
    }

    pub fn copied_text(&self) -> Option<String> {
        match self.clip.content().text {
            Some(Data::Inline(text)) => Some(text),
            _ => None,
        }
    }
}

pub fn act(fake: &mut Fake<Calculator>, act: Act) {
    fake.act(&page(), UserAct { action: Action::of(&act), ..UserAct::default() });
}

pub fn open(fake: &mut Fake<Calculator>, tab: Tab) {
    act(fake, Act::PickTab(tab));
}

pub fn set(fake: &mut Fake<Calculator>, key: &str, value: &str) {
    act(fake, Act::SetField(key.to_owned(), value.to_owned()));
}

pub fn shows(fake: &mut Fake<Calculator>, text: &str) -> bool {
    fake.texts(&page()).iter().any(|shown| shown == text)
}

pub fn look(fake: &mut Fake<Calculator>, query: u64, text: &str) {
    let who = vec![Who::new(PLUGIN_ID, SOURCE)];
    fake.emit(SearchSourceV1::asked(), &Asked::Look(Look { query, text: text.to_owned(), who }));
}

pub fn run(fake: &mut Fake<Calculator>, id: u64, item: &str, action: &str, text: &str) {
    fake.emit(
        SearchSourceV1::run(),
        &Run {
            run: id,
            plugin: PLUGIN_ID.to_owned(),
            source: SOURCE.to_owned(),
            item: item.to_owned(),
            title: String::new(),
            action: action.to_owned(),
            text: text.to_owned(),
        },
    );
}

pub fn input_of(fake: &mut Fake<Calculator>, key: &str) -> Input {
    fn find(node: &Node, key: &str) -> Option<Input> {
        match node {
            Node::Input(input) if input.key == key => Some((**input).clone()),
            Node::Stack(stack) => stack.children.iter().find_map(|child| find(child, key)),
            _ => None,
        }
    }
    let tree = fake.render(&page());
    find(&tree, key).unwrap_or_else(|| panic!("no input {key}"))
}

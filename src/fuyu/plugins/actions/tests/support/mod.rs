#![allow(dead_code)]

use std::sync::{Arc, Mutex, PoisonError};

use actions::Actions;
use fuyu_contracts_ai::ai::AiV1;
use fuyu_contracts_ai::translator::TranslatorV1;
use fuyu_contracts_ai::fake::{FakeAi, FakeTranslator};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_planner::notes::{FakeNotes, NotesV1};
use fuyu_contracts_planner::todos::{Add, Day, Id, List, Listing, Range, Todo, Todos, TodosV1, Update};
use fuyu_contracts_plugins::commands::{CommandsV1, FakeCommands};
use fuyu_contracts_search::source::{FakeSources, Run, SearchSourceV1};
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Point, Surface, UserAct};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_input::clipboard::{ClipboardV1, FakeClipboard};
use fuyu_system_input::hotkey::{FakeHotkey, Hit, HotkeyV1};
use fuyu_system_input::paste::{FakePasting, PasteV1};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::process::{FakeProcess, ProcessV1};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1};
use serde_json::Value;

#[derive(Default)]
pub struct FakeTodos(Mutex<Vec<Add>>);

impl FakeTodos {
    pub fn added(&self) -> Vec<Add> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

fn no<'a, T: Send + 'a>() -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async { Err(Failure::new("not-found", "not here")) })
}

impl Todos for FakeTodos {
    fn list(&self, _: Caller, _: List) -> BoxFuture<'_, Result<Listing, Failure>> {
        no()
    }

    fn get(&self, _: Caller, _: Id) -> BoxFuture<'_, Result<Todo, Failure>> {
        no()
    }

    fn days(&self, _: Caller, _: Range) -> BoxFuture<'_, Result<Vec<Day>, Failure>> {
        no()
    }

    fn add(&self, _: Caller, request: Add) -> BoxFuture<'_, Result<Todo, Failure>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(request);
        Box::pin(async { Ok(Todo { id: "todo-1".into(), ..Todo::default() }) })
    }

    fn update(&self, _: Caller, _: Update) -> BoxFuture<'_, Result<Todo, Failure>> {
        no()
    }

    fn remove(&self, _: Caller, _: Id) -> BoxFuture<'_, Result<(), Failure>> {
        no()
    }
}

#[derive(Default, Clone)]
pub struct Services {
    pub clipboard: Arc<FakeClipboard>,
    pub paste: Arc<FakePasting>,
    pub net: Arc<FakeNet>,
    pub process: Arc<FakeProcess>,
    pub secrets: Arc<FakeSecrets>,
    pub open: Arc<FakeShellIntegration>,
    pub translator: Arc<FakeTranslator>,
    pub ai: Arc<FakeAi>,
    pub todos: Arc<FakeTodos>,
    pub notes: Arc<FakeNotes>,
    pub commands: Arc<FakeCommands>,
    pub hotkeys: Arc<FakeHotkey>,
    pub search: Arc<FakeSources>,
    pub files: Arc<FakeFs>,
    pub legacy: Arc<FakeLegacy>,
    pub island: Arc<FakeIsland>,
    pub hold_commands: bool,
    pub on_mac: bool,
}

pub struct Desk {
    pub fake: Fake<Actions>,
    pub services: Services,
}

pub fn page() -> Surface {
    Surface::new(Point::IslandPage, "main")
}

impl Desk {
    pub fn new() -> Self {
        Self::with(Services::default(), None)
    }

    pub fn spoken(locale: &str) -> Self {
        Self::built(Services::default(), None, locale, None)
    }

    pub fn with(services: Services, state: Option<Value>) -> Self {
        Self::built(services, state, "zh-CN", None)
    }

    pub fn built(
        services: Services,
        state: Option<Value>,
        locale: &str,
        now_ms: Option<u64>,
    ) -> Self {
        let s = services.clone();
        let mut fake = Fake::<Actions>::new()
            .manifest(include_str!("../../Cargo.toml"))
            .locale(locale)
            .serve::<ClipboardV1>(s.clipboard)
            .serve::<PasteV1>(s.paste)
            .serve::<NetV1>(s.net)
            .serve::<ProcessV1>(s.process)
            .serve::<SecretsV1>(s.secrets)
            .serve::<ShellIntegrationV1>(s.open)
            .serve::<TranslatorV1>(s.translator)
            .serve::<AiV1>(s.ai)
            .serve::<TodosV1>(s.todos)
            .serve::<NotesV1>(s.notes)
            .serve::<HotkeyV1>(s.hotkeys)
            .serve::<SearchSourceV1>(s.search)
            .serve::<FsV1>(s.files)
            .serve::<LegacyV1>(s.legacy)
            .serve::<IslandV1>(s.island);
        if !s.hold_commands {
            fake = fake.serve::<CommandsV1>(s.commands);
        }
        if let Some(now_ms) = now_ms {
            fake = fake.at(now_ms);
        }
        if s.on_mac {
            fake = fake.system("macos");
        }
        if let Some(state) = state {
            fake = fake.state(state);
        }
        Self { fake: fake.start(), services }
    }

    pub fn texts(&mut self) -> String {
        self.fake.texts(&page()).join("\n")
    }

    pub fn click(&mut self, label: &str) {
        self.fake.click(&page(), label);
    }

    pub fn home(&mut self) {
        if let Some(back) = self
            .fake
            .texts(&page())
            .into_iter()
            .find(|text| text == "返回" || text == "Back")
        {
            self.click(&back);
        }
    }

    pub fn import(&mut self, doc: &str) {
        self.home();
        self.click("导入");
        self.fake.type_into(&page(), "import", doc);
        self.click("查看");
        self.click("导入");
    }

    pub fn open(&mut self, id: &str) {
        self.home();
        self.fake.tap(&page(), id);
    }

    pub fn picked(&mut self, id: &str, text: &str) {
        let run = Run { run: 7, plugin: "@fuyu/actions".into(), source: "actions".into(), item: id.into(), text: text.into(), ..Run::default() };
        self.fake.emit(SearchSourceV1::run(), &run);
    }

    pub fn press(&mut self, id: &str) {
        self.fake.emit(HotkeyV1::pressed(), &Hit { id: format!("run:{id}") });
    }

    pub fn drop_files(&mut self, paths: &[&str]) {
        let tree = serde_json::to_value(self.fake.render(&page())).unwrap_or_default();
        let action = found(&tree, "onFiles").or_else(|| found(&tree, "on_files")).expect("nothing takes files");
        let action = serde_json::from_value(action).expect("action");
        self.fake.act(&page(), UserAct { action, list: Some("drop".into()), row: None, value: Some(serde_json::json!(paths)) });
    }

    pub fn choose(&mut self, name: &str, value: &str) {
        let tree = serde_json::to_value(self.fake.render(&page())).unwrap_or_default();
        let action = select(&tree, name).expect("no such dropdown");
        let action = serde_json::from_value(action).expect("action");
        self.fake.act(
            &page(),
            UserAct {
                action,
                list: None,
                row: None,
                value: Some(Value::from(value)),
            },
        );
    }

    pub fn forget_clipboard(&self) {
        self.services.clipboard.copy(Default::default(), false);
    }

    pub fn confirmed(&mut self, id: &str, text: Option<&str>) {
        self.open(id);
        self.click("运行");
        let tree = serde_json::to_string(&self.fake.render(&page())).unwrap_or_default();
        if let Some(text) = text {
            let start = tree.find("\"input-").expect("no input box") + 1;
            let key: String = tree[start..].chars().take_while(|c| *c != '"').collect();
            self.fake.type_into(&page(), &key, text);
        }
        if self.fake.texts(&page()).iter().any(|shown| shown == "取消") {
            self.click("运行");
        }
    }

    pub fn ran(&mut self) -> bool {
        self.clipboard().is_some() || !self.services.process.runs().is_empty() || !self.services.net.asked().is_empty()
    }

    pub fn ring(&mut self) {
        let due = Due { id: "next".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
        self.fake.emit(TimerV1::due(), &due);
    }

    pub fn clipboard(&self) -> Option<String> {
        match self.services.clipboard.content().text {
            Some(fuyu_system_input::clipboard::Data::Inline(text)) => Some(text),
            _ => None,
        }
    }
}

fn select(tree: &Value, name: &str) -> Option<Value> {
    match tree {
        Value::Object(entries)
            if entries.get("options").is_some() && entries.values().any(|value| value == name) =>
        {
            entries.get("on").cloned()
        }
        Value::Object(entries) => entries.values().find_map(|value| select(value, name)),
        Value::Array(items) => items.iter().find_map(|value| select(value, name)),
        _ => None,
    }
}

fn found(tree: &Value, key: &str) -> Option<Value> {
    match tree {
        Value::Object(entries) => entries.get(key).cloned().or_else(|| entries.values().find_map(|value| found(value, key))),
        Value::Array(items) => items.iter().find_map(|value| found(value, key)),
        _ => None,
    }
}

pub const COPY: &str = r#"{"format":1,"id":"local/aaaaaaaa","title":"试验","accepts":{"input":"none"},"surfaces":["search","hotkey","island"],"keybinding":"Ctrl+Alt+K","steps":[{"type":"copy","text":"ran"}]}"#;
pub const ID: &str = "local/aaaaaaaa";

pub fn answer(status: u16, headers: &[(&str, &str)], body: &str) -> Vec<Chunk> {
    let headers = headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    let head = Chunk::Head { status, url: String::new(), headers, not_modified: false, validators: Default::default() };
    vec![head, Chunk::Text { text: body.into() }, Chunk::End { bytes: body.len() as u64 }]
}

pub fn sample(name: &str) -> String {
    let path = format!("{}/tests/samples/{name}.fuyu-action.json", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap_or_default()
}

pub fn action(id: &str, rest: &str) -> String {
    format!(r#"{{"format":1,"id":"{id}","title":"试验",{rest}}}"#)
}

use std::sync::{Arc, Mutex, PoisonError};

use fuyu_contracts_ai::ai::{AiV1, Status};
use fuyu_contracts_ai::ask::AskV1;
use fuyu_contracts_ai::fake::{FakeAi, FakeAsk, FakeTranslator};
use fuyu_contracts_ai::translator::TranslatorV1;
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_planner::todos::{Add, Day, Id, List, Listing, Range, Todo, Todos, TodosV1, Update};
use fuyu_contracts_plugins::commands::{Command, CommandsV1, FakeCommands, Plugin as InstalledPlugin};
use fuyu_contracts_search::search::{FakeSearch, SearchV1};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Failure, Surface};
use fuyu_system_input::clipboard::{ClipboardV1, FakeClipboard};
use text_actions::{TextActions, surface};

pub const CARGO: &str = include_str!("../../Cargo.toml");

#[derive(Default)]
pub struct FakeTodos {
    added: Mutex<Vec<Add>>,
    fail: Mutex<Option<Failure>>,
}

impl FakeTodos {
    pub fn added(&self) -> Vec<Add> {
        self.added.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_fail(&self, failure: Option<Failure>) {
        *self.fail.lock().unwrap_or_else(PoisonError::into_inner) = failure;
    }
}

impl Todos for FakeTodos {
    fn list(&self, _caller: Caller, _request: List) -> BoxFuture<'_, Result<Listing, Failure>> {
        Box::pin(std::future::ready(Ok(Listing::default())))
    }

    fn get(&self, _caller: Caller, _request: Id) -> BoxFuture<'_, Result<Todo, Failure>> {
        Box::pin(std::future::ready(Err(Failure::new(Failure::NOT_FOUND, "none"))))
    }

    fn days(&self, _caller: Caller, _request: Range) -> BoxFuture<'_, Result<Vec<Day>, Failure>> {
        Box::pin(std::future::ready(Ok(Vec::new())))
    }

    fn add(&self, _caller: Caller, request: Add) -> BoxFuture<'_, Result<Todo, Failure>> {
        if let Some(failure) = self.fail.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            return Box::pin(std::future::ready(Err(failure)));
        }
        let title = request.title.clone();
        self.added.lock().unwrap_or_else(PoisonError::into_inner).push(request);
        Box::pin(std::future::ready(Ok(Todo::new("t1".into(), title))))
    }

    fn update(&self, _caller: Caller, _request: Update) -> BoxFuture<'_, Result<Todo, Failure>> {
        Box::pin(std::future::ready(Err(Failure::new(Failure::UNSUPPORTED, "unused"))))
    }

    fn remove(&self, _caller: Caller, _request: Id) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(std::future::ready(Ok(())))
    }
}

pub fn bound(open: Option<&str>, explain: Option<&str>) -> Vec<Command> {
    let one = |plugin: &str, id: &str, key: Option<&str>| Command::new().with_plugin(plugin.into()).with_id(id.into()).with_key(key.map(str::to_owned));
    vec![one("@a/other", "open", Some("F1")), one("@fuyu/text-actions", "open", open), one("@fuyu/text-actions", "explain", explain)]
}

pub struct World {
    pub ai: Arc<FakeAi>,
    pub ask: Arc<FakeAsk>,
    pub translator: Arc<FakeTranslator>,
    pub todos: Arc<FakeTodos>,
    pub search: Arc<FakeSearch>,
    pub commands: Arc<FakeCommands>,
    pub clipboard: Arc<FakeClipboard>,
    pub island: Arc<FakeIsland>,
}

impl Default for World {
    fn default() -> Self {
        let commands = Arc::new(FakeCommands::default());
        commands.set_commands(bound(Some("Alt+Shift+S"), Some("Ctrl+Alt+D")));
        commands.set_plugins(vec![
            InstalledPlugin::new().with_id("@fuyu/text-actions".into()).with_title("划词动作".into()).with_on(true),
            InstalledPlugin::new().with_id("@fuyu/todos".into()).with_title("待办".into()).with_on(true),
            InstalledPlugin::new().with_id("@fuyu/search".into()).with_title("搜索".into()).with_on(true),
        ]);
        Self {
            ai: Arc::new(FakeAi::default()),
            ask: Arc::new(FakeAsk::default()),
            translator: Arc::new(FakeTranslator::default()),
            todos: Arc::new(FakeTodos::default()),
            search: Arc::new(FakeSearch::default()),
            commands,
            clipboard: Arc::new(FakeClipboard::default()),
            island: Arc::new(FakeIsland::default()),
        }
    }
}

impl World {
    pub fn ready_ai() -> Self {
        let world = Self::default();
        world.ai.set_status(Status::new().with_engine("fake".into()).with_ready(true).with_local(true));
        world
    }

    pub fn fake(&self) -> Fake<TextActions> {
        self.fake_without_island().serve::<IslandV1>(self.island.clone())
    }

    pub fn fake_without_island(&self) -> Fake<TextActions> {
        Fake::<TextActions>::new()
            .manifest(CARGO)
            .serve::<AiV1>(self.ai.clone())
            .serve::<TranslatorV1>(self.translator.clone())
            .serve::<TodosV1>(self.todos.clone())
            .serve::<SearchV1>(self.search.clone())
            .serve::<AskV1>(self.ask.clone())
            .serve::<CommandsV1>(self.commands.clone())
            .serve::<ClipboardV1>(self.clipboard.clone())
    }

    pub fn fake_without_ai(&self) -> Fake<TextActions> {
        Fake::<TextActions>::new()
            .manifest(CARGO)
            .serve::<TranslatorV1>(self.translator.clone())
            .serve::<TodosV1>(self.todos.clone())
            .serve::<SearchV1>(self.search.clone())
            .serve::<AskV1>(self.ask.clone())
            .serve::<CommandsV1>(self.commands.clone())
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<IslandV1>(self.island.clone())
    }
}

pub fn page() -> Surface {
    surface()
}

pub fn shows(fake: &mut Fake<TextActions>, text: &str) -> bool {
    fake.texts(&page()).iter().any(|item| item.contains(text))
}

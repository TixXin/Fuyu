#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use ask::{AskPlugin, surface};
use fuyu_contracts_ai::ai::{AiV1, Piece, Status};
use fuyu_contracts_ai::fake::FakeAi;
use fuyu_contracts_capture::actions::{FakeScreenshotActions, ScreenshotActionsV1};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_planner::notes::{FakeNotes, NotesV1};
use fuyu_contracts_planner::todos::{
    Add, Day, Id, List, Listing, Range, Todo, Todos, TodosV1, Update,
};
use fuyu_plugin::api::{
    BoxFuture, Caller, Failure, Frame, Inbound, Outbound, PROTOCOL, Start, raw,
};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{BYTE_LIMIT, Node, check};
use fuyu_plugin::{Runtime, Surface};
use fuyu_system_base::blob::{BlobV1, FakeBlob};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_capture::pick::{FakeScreenPick, ScreenPickV1};
use fuyu_system_image::image::{FakeImage, ImageV1};
use fuyu_system_image::ocr::{FakeOcr, OcrV1};
use fuyu_system_input::clipboard::{ClipboardV1, FakeClipboard};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};

pub const CARGO: &str = include_str!("../../Cargo.toml");

#[derive(Default)]
struct TodoState {
    added: Vec<Add>,
    off: bool,
}

#[derive(Default)]
pub struct FakeTodos(Mutex<TodoState>);

impl FakeTodos {
    pub fn added(&self) -> Vec<Add> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .added
            .clone()
    }

    pub fn set_off(&self, off: bool) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).off = off;
    }
}

fn ready<T: Send + 'static>(value: Result<T, Failure>) -> BoxFuture<'static, Result<T, Failure>> {
    Box::pin(std::future::ready(value))
}

impl Todos for FakeTodos {
    fn list(&self, _: Caller, _: List) -> BoxFuture<'_, Result<Listing, Failure>> {
        ready(Ok(Listing::default()))
    }

    fn get(&self, _: Caller, _: Id) -> BoxFuture<'_, Result<Todo, Failure>> {
        ready(Err(Failure::new(Failure::NOT_FOUND, "missing")))
    }

    fn days(&self, _: Caller, _: Range) -> BoxFuture<'_, Result<Vec<Day>, Failure>> {
        ready(Ok(Vec::new()))
    }

    fn add(&self, _: Caller, request: Add) -> BoxFuture<'_, Result<Todo, Failure>> {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if held.off {
            return ready(Err(Failure::new(Failure::NOT_READY, "todos off")));
        }
        let title = request.title.clone();
        held.added.push(request);
        let id = format!("todo-{}", held.added.len());
        ready(Ok(Todo {
            id,
            title,
            ..Todo::default()
        }))
    }

    fn update(&self, _: Caller, _: Update) -> BoxFuture<'_, Result<Todo, Failure>> {
        ready(Err(Failure::new(Failure::UNSUPPORTED, "unused")))
    }

    fn remove(&self, _: Caller, _: Id) -> BoxFuture<'_, Result<(), Failure>> {
        ready(Ok(()))
    }
}

pub struct World {
    pub ai: Arc<FakeAi>,
    pub todos: Arc<FakeTodos>,
    pub notes: Arc<FakeNotes>,
    pub clipboard: Arc<FakeClipboard>,
    pub blobs: Arc<FakeBlob>,
    pub image: Arc<FakeImage>,
    pub ocr: Arc<FakeOcr>,
    pub pick: Arc<FakeScreenPick>,
    pub actions: Arc<FakeScreenshotActions>,
    pub island: Arc<FakeIsland>,
    pub legacy: Arc<FakeLegacy>,
    pub timer: Arc<FakeTimer>,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    pub fn new() -> Self {
        let blobs = Arc::new(FakeBlob::default());
        let notes = Arc::new(FakeNotes::default());
        notes.set_today("2027-01-15");
        let ai = Arc::new(FakeAi::default());
        ai.set_status(Status {
            engine: "deepseek".to_owned(),
            ready: true,
            missing: None,
            local: false,
            pictures: false,
        });
        Self {
            ai,
            todos: Arc::new(FakeTodos::default()),
            notes,
            clipboard: Arc::new(FakeClipboard::default()),
            image: Arc::new(FakeImage::keeping(Arc::clone(&blobs))),
            blobs,
            ocr: Arc::new(FakeOcr::default()),
            pick: Arc::new(FakeScreenPick::default()),
            actions: Arc::new(FakeScreenshotActions::default()),
            island: Arc::new(FakeIsland::default()),
            legacy: Arc::new(FakeLegacy::default()),
            timer: Arc::new(FakeTimer::default()),
        }
    }

    pub fn fake(&self) -> Fake<AskPlugin> {
        self.fake_without_ai().serve::<AiV1>(self.ai.clone())
    }

    pub fn fake_without_ai(&self) -> Fake<AskPlugin> {
        Fake::<AskPlugin>::new()
            .manifest(CARGO)
            .serve::<TodosV1>(self.todos.clone())
            .serve::<NotesV1>(self.notes.clone())
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<BlobV1>(self.blobs.clone())
            .serve::<ImageV1>(self.image.clone())
            .serve::<OcrV1>(self.ocr.clone())
            .serve::<ScreenPickV1>(self.pick.clone())
            .serve::<ScreenshotActionsV1>(self.actions.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<TimerV1>(self.timer.clone())
    }

    pub fn open(&self) -> Fake<AskPlugin> {
        let mut fake = self.fake().start();
        fake.show(&page());
        fake
    }
}

pub fn page() -> Surface {
    surface()
}

pub fn shows(fake: &mut Fake<AskPlugin>, needle: &str) -> bool {
    fake.texts(&page()).iter().any(|line| line.contains(needle))
}

pub fn send_piece(fake: &mut Fake<AskPlugin>, call_id: u64, piece: &Piece) {
    fake.send(Inbound::Part {
        id: call_id,
        body: raw(piece).expect("piece json"),
    });
}

pub fn latest_ask_call(fake: &Fake<AskPlugin>) -> Option<u64> {
    fake.calls()
        .iter()
        .rev()
        .find(|call| call.service == "ai/v1" && call.method == "ask")
        .map(|call| call.id)
}

pub fn render_at_width(plugin_state: Option<serde_json::Value>, locale: &str, width: u32) -> Node {
    let mut runtime = Runtime::<AskPlugin>::default();
    let state = plugin_state.as_ref().map(|val| raw(val).expect("state"));
    let _ = runtime.turn(vec![Ok(Inbound::Start(Box::new(Start {
        id: 1,
        protocol: PROTOCOL,
        settings: BTreeMap::from([
            ("keepOpenWhileAsking".to_owned(), serde_json::Value::Bool(true)),
            ("pasteClipboardOnOpen".to_owned(), serde_json::Value::Bool(false)),
        ]),
        state,
        memory: None,
        locale: locale.to_owned(),
        utc_offset_min: 480,
        data_dir: String::new(),
        system: "windows".to_owned(),
    })))]);
    let out = runtime.turn(vec![Ok(Inbound::Render {
        id: 2,
        surface: page(),
        frame: Frame {
            width,
            height: 360,
            dark: true,
        },
    })]);
    let node_body = out
        .into_iter()
        .find_map(|msg| match msg {
            Outbound::Done { id: 2, body } => Some(body),
            _ => None,
        })
        .expect("rendered node");
    assert!(
        node_body.get().len() <= BYTE_LIMIT,
        "tree json {} exceeds {BYTE_LIMIT}",
        node_body.get().len()
    );
    let node: Node = serde_json::from_str(node_body.get()).expect("valid Node");
    check(&node).expect("valid view tree");
    node
}

pub fn render_chat_at_width(locale: &str, width: u32) -> Node {
    let mut runtime = Runtime::<AskPlugin>::default();
    let _ = runtime.turn(vec![Ok(Inbound::Start(Box::new(Start {
        id: 1,
        protocol: PROTOCOL,
        settings: BTreeMap::from([
            ("keepOpenWhileAsking".to_owned(), serde_json::Value::Bool(true)),
            ("pasteClipboardOnOpen".to_owned(), serde_json::Value::Bool(false)),
        ]),
        state: None,
        memory: None,
        locale: locale.to_owned(),
        utc_offset_min: 480,
        data_dir: String::new(),
        system: "windows".to_owned(),
    })))]);
    let submit = fuyu_plugin::api::UserAct {
        action: fuyu_plugin::view::Action::of(&ask::Act::Submit),
        value: Some(serde_json::Value::String("什么是浮屿".to_owned())),
        ..Default::default()
    };
    let out = runtime.turn(vec![Ok(Inbound::Act {
        seq: 2,
        surface: page(),
        act: submit,
    })]);
    let ask_call_id = out
        .into_iter()
        .find_map(|msg| match msg {
            Outbound::Call {
                id,
                service,
                method,
                ..
            } if service == "ai/v1" && method == "ask" => Some(id),
            _ => None,
        })
        .expect("ask call");
    let _ = runtime.turn(vec![
        Ok(Inbound::Part {
            id: ask_call_id,
            body: raw(&Piece::From {
                engine: "custom".to_owned(),
                local: true,
            })
            .expect("from"),
        }),
        Ok(Inbound::Part {
            id: ask_call_id,
            body: raw(&Piece::Text {
                text: "桌面效率悬浮岛".to_owned(),
            })
            .expect("text"),
        }),
        Ok(Inbound::Done {
            id: ask_call_id,
            body: raw(&()).expect("done"),
        }),
    ]);
    let rendered = runtime.turn(vec![Ok(Inbound::Render {
        id: 99,
        surface: page(),
        frame: Frame {
            width,
            height: 360,
            dark: true,
        },
    })]);
    let body = rendered
        .into_iter()
        .find_map(|msg| match msg {
            Outbound::Done { id: 99, body } => Some(body),
            _ => None,
        })
        .expect("rendered");
    let node: Node = serde_json::from_str(body.get()).expect("valid node");
    check(&node).expect("valid tree");
    node
}

mod act;
pub mod item;
mod menu;
mod page;
pub mod serve;
pub mod shelf;
pub mod widget;
pub mod work;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use fuyu_contracts_clipboard::shelf::FileShelfV1;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Row, Surface, Texts};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_data::fs::FsV1;
use serde::{Deserialize, Serialize};

use crate::item::{Item, Target, Thumb};
use crate::serve::Server;
use crate::shelf::{Found, Rules, Shared};
use crate::work::{Made, Seen, Trouble};

pub const PAGE: &str = "main";
pub const LIST: &str = "files";
pub const SEARCH: &str = "search";
pub const COUNT: &str = "count";
pub const UNDO_SECONDS: u32 = 10;

const CLEAN_TIMER: &str = "clean";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Copied,
    Already,
    NotThere(usize),
    Full(usize),
    LeftOut(Vec<String>, usize),
    Trouble(Trouble),
}

pub struct Undo {
    pub id: String,
    pub items: Vec<Item>,
}

pub struct Busy {
    pub files: u32,
    pub of: u32,
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct Screen {
    pub query: String,
    pub pinned: bool,
    pub picked: Vec<String>,
    pub peek: Option<String>,
    pub notice: Option<Notice>,
    pub undo: Option<Undo>,
    pub busy: Option<Busy>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FileShelf {
    pub shelf: Shared,
    pub grid: bool,
    #[serde(skip)]
    pub screen: Screen,
    #[serde(skip)]
    removals: u32,
    #[serde(skip)]
    looking: bool,
    #[serde(skip)]
    swept: bool,
    #[serde(skip)]
    shrinking: bool,
    #[serde(skip)]
    armed: Option<i64>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Search,
    Filter,
    Layout,
    Picked,
    Peek,
    Rename,
    Dropped,
    Dragged,
    Open,
    Folder,
    Copy,
    CopyPath,
    Convert(Target),
    Pack,
    Stop,
    Pin(bool),
    Remove,
    Undo,
    Gone,
    ClearMissing,
    Clear,
    Page,
    #[serde(skip)]
    Landed(Landed),
    #[serde(skip)]
    Looked(Result<Vec<Found>, Failure>),
    #[serde(skip)]
    Did(Seen<()>, Option<Notice>),
    #[serde(skip)]
    Made(Seen<Made>),
    #[serde(skip)]
    Packing(u32, u32),
    #[serde(skip)]
    Swept(Vec<String>),
    #[serde(skip)]
    Shrunk(String, bool),
    #[serde(skip)]
    Touched(Vec<Item>),
    #[serde(skip)]
    Due(Due),
}

pub struct Landed {
    found: Vec<Found>,
    refused: usize,
    over: usize,
}

impl Plugin for FileShelf {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.point == Point::Widget {
            return widget::widget(self, env.frame().width, env.frame().height, env);
        }
        page::page(self, env)
    }

    fn rows(&self, _surface: &Surface, list: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
        if list == LIST { page::rows(self, env, from, to) } else { Vec::new() }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.shelf.lock().rules = Rules::read(cx);
        cx.provide::<FileShelfV1>(Arc::new(Server { shelf: self.shelf.clone(), fs: cx.service::<FsV1>(), handle: cx.handle() }));
        cx.watch(TimerV1::due(), (), Act::Due);
        self.clean(cx);
        let kept = self.shelf.lock().items.iter().map(|item| item.id.clone()).collect();
        cx.run(work::sweep(cx.service::<FsV1>(), kept), Act::Swept);
        self.trail(cx);
        self.arm(cx);
    }

    fn visible(&mut self, _surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible {
            self.look(cx);
        } else {
            self.screen.notice = None;
            self.screen.peek = None;
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.shelf.lock().rules = Rules::read(cx);
        self.clean(cx);
        self.settle(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Landed(landed) => self.landed(landed, cx),
            Act::Looked(found) => self.looked(found, cx),
            Act::Did(seen, good) => {
                self.screen.notice = seen.done.err().map(Notice::Trouble).or(good);
                self.note(&seen.found, cx);
            }
            Act::Made(seen) => self.made(seen, cx),
            Act::Packing(files, of) => {
                if let Some(busy) = &mut self.screen.busy {
                    (busy.files, busy.of) = (files, of);
                }
            }
            Act::Swept(made) => {
                self.swept = true;
                for id in &made {
                    self.shelf.lock().set_thumb(id, Thumb::Made);
                }
                self.shrink(cx);
            }
            Act::Shrunk(id, made) => self.shrunk(&id, made, cx),
            Act::Touched(pushed_out) => {
                self.forget(&pushed_out, cx);
                self.settle(cx);
            }
            Act::Gone => {
                let known = self.screen.undo.as_ref().map(|undo| undo.id.clone());
                if known.is_some() && known == cx.value() {
                    self.gone(cx);
                }
            }
            Act::Due(due) if due.id == CLEAN_TIMER => {
                self.armed = None;
                self.clean(cx);
                self.settle(cx);
            }
            Act::Due(_) => {}
            user => self.user(user, cx),
        }
    }
}

fuyu_plugin::export!(FileShelf);

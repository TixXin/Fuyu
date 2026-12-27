mod act;
pub mod item;
mod menu;
pub mod old;
mod page;
pub mod serve;
pub mod services;
pub mod shelf;
pub mod shots;
pub mod widget;
pub mod work;

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use fuyu_contracts_capture::actions::{Run as ShotRun, ScreenshotActionsV1};
use fuyu_contracts_clipboard::shelf::FileShelfV1;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Row, Surface, Texts};
use fuyu_system_base::timer::{Due, TimerV1};
use serde::{Deserialize, Serialize};

use crate::item::{Item, Target, Thumb};
use crate::old::Old;
use crate::serve::Server;
use crate::services::FsV1;
use crate::shelf::{Found, Rules, Shared};
use crate::shots::CopiedShot;
use crate::work::{Made, Seen, Trouble};

pub const PAGE: &str = "main";
pub const LIST: &str = "files";
pub const SEARCH: &str = "search";
pub const COUNT: &str = "count";
pub const UNDO_SECONDS: u32 = 10;

const CLEAN_TIMER: &str = "clean";
const UNDO_TIMER: &str = "undo";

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
    pub at_ms: i64,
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
    pub widget_notice: Option<Notice>,
    pub undo: Option<Undo>,
    pub busy: Option<Busy>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FileShelf {
    pub shelf: Shared,
    pub grid: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub layout_chosen: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub imported: bool,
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
    #[serde(skip)]
    offered_locale: String,
    #[serde(skip)]
    pending_shots: VecDeque<ShotRun>,
    #[serde(skip)]
    taking_shot: bool,
    #[serde(skip)]
    show_count_override: Option<bool>,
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
    Landed(Landed, bool),
    #[serde(skip)]
    Looked(Result<Vec<Found>, Failure>),
    #[serde(skip)]
    Did(Seen<()>, Option<Notice>, bool),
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
    #[serde(skip)]
    OfferShot,
    #[serde(skip)]
    ShotOffered(Result<(), Failure>),
    #[serde(skip)]
    Shot(ShotRun),
    #[serde(skip)]
    ShotCopied(u64, Result<CopiedShot, Failure>),
    #[serde(skip)]
    OldRead(Result<Option<Old>, Failure>),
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

    fn rows(&self, request: fuyu_plugin::RowsRequest<'_>) -> Vec<Row> {
        let fuyu_plugin::RowsRequest { surface, list, from, to, env, .. } = request;
        if surface.point != Point::Widget && list == LIST {
            page::rows(self, env, from, to)
        } else {
            Vec::new()
        }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.shelf.lock().rules = Rules::read(cx);
        cx.provide::<FileShelfV1>(Arc::new(Server { shelf: self.shelf.clone(), fs: cx.service::<FsV1>(), handle: cx.handle() }));
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(ScreenshotActionsV1::wanted(), (), |()| Act::OfferShot);
        cx.watch(ScreenshotActionsV1::run(), (), Act::Shot);
        self.offer_shot(cx);
        self.clean(cx);
        let data_dir = cx.data_dir().to_owned();
        let (kept_thumbs, kept_shots) = {
            let shelf = self.shelf.lock();
            let thumbs = shelf.items.iter().map(|item| item.id.clone()).collect();
            let shots = shelf.items.iter().filter_map(|item| shots::own_shot_name(&item.path, &data_dir)).collect();
            (thumbs, shots)
        };
        cx.run(work::sweep(cx.service::<FsV1>(), kept_thumbs, kept_shots), Act::Swept);
        if !self.imported {
            cx.run(
                old::fetch(cx.service::<crate::services::LegacyV1>(), cx.service::<FsV1>(), cx.service::<TimerV1>()),
                Act::OldRead,
            );
        }
        self.trail(cx);
        self.arm(cx);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible {
            self.look(cx);
        } else if surface.point == Point::Widget {
            self.screen.widget_notice = None;
        } else {
            self.screen.notice = None;
            self.screen.peek = None;
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.show_count_override = None;
        self.shelf.lock().rules = Rules::read(cx);
        if self.offered_locale != cx.locale() {
            self.offer_shot(cx);
        }
        self.clean(cx);
        self.settle(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        if self.offered_locale != cx.locale() {
            self.offer_shot(cx);
        }
        match act {
            Act::Landed(landed, on_widget) => self.landed(landed, on_widget, cx),
            Act::Looked(found) => self.looked(found, cx),
            Act::Did(seen, good, on_widget) => {
                let next = seen.done.err().map(Notice::Trouble).or(good);
                self.set_notice(on_widget, next);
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
                self.next_shot(cx);
            }
            Act::Shrunk(id, made) => self.shrunk(&id, made, cx),
            Act::Touched(pushed_out) => {
                self.forget(&pushed_out, cx);
                self.keep_picked();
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
            Act::Due(due) if due.id == UNDO_TIMER => self.expire_undo(cx),
            Act::Due(_) => {}
            Act::OfferShot => self.offer_shot(cx),
            Act::ShotOffered(Err(failure)) => eprintln!("screenshot action was not set: {}", failure.code),
            Act::ShotOffered(Ok(())) => {}
            Act::Shot(run) => self.queue_shot(run, cx),
            Act::ShotCopied(run, outcome) => self.shot_copied(run, outcome, cx),
            Act::OldRead(found) => self.old_read(found, cx),
            user => self.user(user, cx),
        }
    }
}

fuyu_plugin::export!(FileShelf);

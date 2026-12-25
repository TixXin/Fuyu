mod act;
mod intake;
pub mod menu;
pub mod picture;
pub mod save;
mod serve;
pub mod shots;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use fuyu_contracts_capture::actions::{Run, ScreenshotActionsV1};
use fuyu_contracts_capture::pins::PinsV1;
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::column;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts};
use fuyu_system_capture::pin_window::{Listed, PinEvent, PinWindowV1, Shown};
use fuyu_system_capture::screen::Point;
use fuyu_system_data::fs::{At, FsV1, Listing};
use fuyu_system_image::image::ImageV1;
use fuyu_system_input::clipboard::ClipboardV1;
use serde::{Deserialize, Serialize};

pub use crate::intake::Added;

fn window_id(n: u64) -> String {
    format!("pin-{n}")
}

fn number(id: &str) -> Option<u64> {
    id.strip_prefix("pin-")?.parse().ok()
}

fn full(data_dir: &str, file: &str) -> String {
    if data_dir.is_empty() {
        file.to_owned()
    } else {
        format!("{}/{file}", data_dir.trim_end_matches(['/', '\\']))
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    pub n: u64,
    pub rev: u32,
    pub at: Option<Point>,
    pub zoom: f32,
    pub opacity: f32,
    pub folded: bool,
    scale: f32,
    #[serde(skip)]
    changing: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pins {
    pub pins: Vec<Pin>,
    next: u64,
    kept: bool,
    #[serde(skip)]
    hidden: bool,
    #[serde(skip)]
    known: bool,
    #[serde(skip)]
    asked: bool,
    #[serde(skip)]
    before: u64,
    #[serde(skip)]
    counter: Arc<AtomicU64>,
    #[serde(skip)]
    offered: String,
}

pub struct Made {
    n: u64,
    rev: u32,
    done: Result<(), Failure>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    #[serde(skip)]
    Added(Added),
    #[serde(skip)]
    Pasted(Result<Option<Added>, Failure>),
    #[serde(skip)]
    Window(PinEvent),
    #[serde(skip)]
    Listed(Result<Listed, Failure>),
    #[serde(skip)]
    Opened(u64, Result<Shown, Failure>),
    #[serde(skip)]
    Restored(Vec<(u64, Result<Shown, Failure>)>),
    #[serde(skip)]
    Updated(Result<Shown, Failure>),
    #[serde(skip)]
    Made(Made),
    #[serde(skip)]
    Swept(Result<Listing, Failure>),
    #[serde(skip)]
    Wanted,
    #[serde(skip)]
    Offered(Result<(), Failure>),
    #[serde(skip)]
    Pressed(Run),
    #[serde(skip)]
    PinnedShot(u64, Result<Added, Failure>),
    #[serde(skip)]
    Beautified(u64, Result<(), Failure>),
}

impl Plugin for Pins {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, _env: &Env) -> Node {
        column(Vec::<Node>::new()).into()
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.before = self.next;
        self.counter = Arc::new(AtomicU64::new(self.next));
        cx.watch(PinWindowV1::events(), (), Act::Window);
        let server = serve::Server {
            fs: cx.service::<FsV1>(),
            image: cx.service::<ImageV1>(),
            windows: cx.service::<PinWindowV1>(),
            counter: Arc::clone(&self.counter),
            handle: cx.handle(),
        };
        cx.provide::<PinsV1>(Arc::new(server));
        cx.watch(ScreenshotActionsV1::wanted(), (), |()| Act::Wanted);
        cx.watch(ScreenshotActionsV1::run(), (), Act::Pressed);
        self.offer(cx);
        let windows = cx.service::<PinWindowV1>();
        cx.run(async move { windows.list(Caller::default(), ()).await }, Act::Listed);
        if self.kept {
            let fs = cx.service::<FsV1>();
            let folder = At { path: intake::FOLDER.to_owned() };
            cx.run(async move { fs.list(Caller::default(), folder).await }, Act::Swept);
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        if self.offered != cx.locale() {
            self.offer(cx);
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "clipboard" => {
                let n = self.counter.fetch_add(1, Ordering::Relaxed) + 1;
                let clipboard = cx.service::<ClipboardV1>();
                let blob = cx.service::<fuyu_system_base::blob::BlobV1>();
                let (fs, image) = (cx.service::<FsV1>(), cx.service::<ImageV1>());
                cx.run(intake::from_clipboard(clipboard, blob, fs, image, n), Act::Pasted);
            }
            "toggle" => self.toggle(cx),
            "close-all" => self.close_all(cx),
            _ => {}
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Added(added) => self.add(added, cx),
            Act::Pasted(Ok(Some(added))) => self.add(added, cx),
            Act::Pasted(Ok(None)) => self.notice("banner.noPicture", cx),
            Act::Pasted(Err(failure)) => {
                eprintln!("the copied picture was not pinned: {}", failure.code);
                self.notice("banner.failed", cx);
            }
            Act::Window(event) => self.heard(event, cx),
            Act::Listed(Ok(listed)) => self.listed(listed, cx),
            Act::Listed(Err(failure)) => {
                eprintln!("the pin windows did not answer: {}", failure.code);
                self.knows(false, cx);
            }
            Act::Opened(n, result) => self.opened(n, result, cx),
            Act::Restored(results) => self.restored(results, cx),
            Act::Updated(Ok(shown)) => self.moved(&shown, cx),
            Act::Updated(Err(failure)) => eprintln!("a pin window was not changed: {}", failure.code),
            Act::Made(made) => self.made(made, cx),
            Act::Swept(Ok(listing)) => self.sweep(listing, cx),
            Act::Wanted => self.offer(cx),
            Act::Offered(Err(failure)) => eprintln!("the buttons on screenshots were not set: {}", failure.code),
            Act::Pressed(run) => self.pressed(run, cx),
            Act::PinnedShot(run, added) => self.pinned_shot(run, added, cx),
            Act::Beautified(run, done) => Self::ran(run, done, "shot.notBeautified", cx),
            Act::Offered(Ok(())) | Act::Swept(Err(_)) => {}
        }
    }
}

fuyu_plugin::export!(Pins);

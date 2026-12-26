mod address;
mod book;
mod find;
mod link;
mod old;
mod page;
mod phrase;
mod run;
mod serve;
mod store;
mod synced;

use std::sync::Arc;

use fuyu_contracts_clipboard::snippets::SnippetsV1;
use fuyu_contracts_sync::data::{Asked, SyncDataV1};
use fuyu_contracts_search::source::{Run, SearchSourceV1};
use fuyu_plugin::api::Closed;
use fuyu_plugin::view::{Node, Row};
use fuyu_plugin::{Cx, Env, Failure, Plugin, Surface, Texts};
use fuyu_system_base::blob::BlobV1;
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_data::db::DbV1;
use fuyu_system_data::fs::FsV1;
use fuyu_system_input::clipboard::{Change, ClipboardV1, Watch};
use serde::{Deserialize, Serialize};

pub use address::{Rules, label, normalize, offered, sites};
pub use link::{export, file_name, parse};
pub use old::Old;
pub use page::{LINK_LIST, PHRASE_LIST};
pub use phrase::expand;
pub use store::{DB_PATH, Loaded};

use book::{Shared, lock};

pub const TAB_PHRASES: &str = "phrases";
pub const TAB_LINKS: &str = "links";

#[derive(Serialize, Deserialize)]
pub enum Act {
    Tab,
    Query,
    New,
    Edit(String),
    Title,
    Text,
    Save,
    Cancel,
    Copy(String),
    Delete(String),
    Open(String),
    Remove(String),
    Move,
    Drop,
    Import,
    Export,
    ShowFolder,
    Bookmark,
    Synced(Box<Asked>),
    Offer,
    #[serde(skip)]
    Opened(Result<Loaded, Failure>),
    #[serde(skip)]
    OldRead(Option<Old>),
    #[serde(skip)]
    Carried(Result<Vec<String>, Failure>),
    #[serde(skip)]
    Flushed(Result<(), Failure>),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Touched,
    #[serde(skip)]
    Clip(Box<Change>),
    #[serde(skip)]
    Copied(Result<(), Failure>),
    #[serde(skip)]
    Shown(Result<(), Failure>),
    #[serde(skip)]
    Exported(Result<String, Failure>),
    #[serde(skip)]
    Imported(Result<Vec<(String, String)>, Failure>),
    #[serde(skip)]
    Wanted,
    #[serde(skip)]
    Run(Box<Run>),
    #[serde(skip)]
    Ran(u64, Result<(), Failure>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Copied,
    Imported(usize),
    NoAddresses,
    SetAside(String),
    Plain(&'static str),
}

#[derive(Debug, Default)]
pub struct Draft {
    pub id: Option<String>,
    pub key: u64,
    pub title: String,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct Screen {
    pub query: String,
    pub draft: Option<Draft>,
    pub drafts: u64,
    pub notice: Option<Notice>,
    pub exported: Option<String>,
    waiting: bool,
    pressed: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Snippets {
    seen: u64,
    tab: String,
    offer: Option<String>,
    #[serde(skip)]
    book: Shared,
    #[serde(skip)]
    screen: Screen,
    #[serde(skip)]
    failures: u32,
}

impl Plugin for Snippets {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        page::page(self, env)
    }

    fn rows(&self, request: fuyu_plugin::RowsRequest<'_>) -> Vec<Row> {
        let fuyu_plugin::RowsRequest { list, from, to, env, .. } = request;
        page::rows(self, list, from, to, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.tick(cx);
        let server = serve::Server { book: Arc::clone(&self.book), services: self.services(cx), handle: cx.handle() };
        cx.provide::<SnippetsV1>(Arc::new(server));
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(SearchSourceV1::wanted(), (), |()| Act::Wanted);
        cx.watch(SearchSourceV1::run(), (), |run| Act::Run(Box::new(run)));
        cx.watch(SyncDataV1::asked(), (), |asked| Act::Synced(Box::new(asked)));
        cx.watch(SyncDataV1::wanted(), (), |()| Act::Offer);
        Self::offer(cx);
        let after = (self.seen > 0).then_some(self.seen);
        cx.watch(ClipboardV1::watch(), Watch::new().with_after(after), |change| Act::Clip(Box::new(change)));
        cx.run(store::open(cx.service::<DbV1>()), Act::Opened);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        self.tick(cx);
        self.handle(act, cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        if !cx.setting::<bool>("notice") {
            self.offer = None;
            cx.hide_banner(run::BANNER);
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        self.tick(cx);
        match command {
            "phrases" => self.tab = TAB_PHRASES.to_owned(),
            "bookmarks" => self.tab = TAB_LINKS.to_owned(),
            _ => {}
        }
    }

    fn banner_closed(&mut self, id: &str, _why: Closed, _cx: &mut Cx<Act>) {
        if id == run::BANNER {
            self.offer = None;
        }
    }
}

impl Snippets {
    fn services(&self, cx: &Cx<Act>) -> serve::Services {
        serve::Services {
            clipboard: cx.service::<ClipboardV1>(),
            blob: cx.service::<BlobV1>(),
            db: cx.service::<DbV1>(),
            fs: cx.service::<FsV1>(),
        }
    }

    fn tick(&mut self, cx: &mut Cx<Act>) {
        let offset = cx.local_ms() as i64 - cx.now_ms() as i64;
        lock(&self.book).offset_ms = offset;
    }
}

fuyu_plugin::export!(Snippets);

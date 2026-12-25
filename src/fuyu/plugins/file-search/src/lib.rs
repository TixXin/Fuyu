pub mod find;
pub mod model;
pub mod open;
mod page;
pub mod recent;
pub mod source;
pub mod stop;
pub mod tools;

use std::collections::BTreeSet;

use fuyu_contracts_island::{IslandV1, Settings as IslandSettings};
use fuyu_contracts_search::source::{Asked, Look, Ran, Run, SearchSourceV1};
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts, export};
use fuyu_system_integration::shell::{Open, ShellIntegrationV1};
use serde::{Deserialize, Serialize};

use crate::find::{Ask, Found, Scope, Status, search};
use crate::model::{Hit, key, RECENT, item_id, normalize_query};
use crate::open::Went;
use crate::stop::Halt;
use crate::tools::{Services, Tools, Wanted};

const PAGE: &str = "main";
const PAGE_TIMEOUT_MS: u64 = 4_000;
const DEBOUNCE_MS: u64 = 140;
const START_WAIT_MS: u64 = 1_500;
const LONG_KEPT: usize = 200;
const DOWNLOAD: &str = "https://www.voidtools.com/downloads/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Network,
    Gone,
    Failed(String),
    Download(String),
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FileSearch {
    remembered: String,
    opened: Vec<Hit>,
    network: BTreeSet<String>,
    #[serde(skip)]
    confirm: Option<String>,
    long: Vec<(String, String)>,
    #[serde(skip)]
    query: String,
    #[serde(skip)]
    shown: Found,
    #[serde(skip)]
    recent: Vec<Hit>,
    #[serde(skip)]
    home: String,
    #[serde(skip)]
    searching: Option<Halt>,
    #[serde(skip)]
    asked: Option<Halt>,
    #[serde(skip)]
    tools: Option<Tools>,
    #[serde(skip)]
    looked: Option<Tools>,
    #[serde(skip)]
    notice: Option<Notice>,
    #[serde(skip)]
    seen: Option<Surface>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Typed,
    Clear,
    Chip(usize),
    Retry,
    Start,
    #[serde(skip)]
    Started(Result<(), Failure>),
    Look,
    Settings,
    Download,
    Open(String, String),
    Reveal(String, String),
    #[serde(skip)]
    Found(Option<Box<Found>>),
    #[serde(skip)]
    Recent(Vec<Hit>, Vec<String>),
    #[serde(skip)]
    Home(String),
    #[serde(skip)]
    Looked(Tools),
    #[serde(skip)]
    Went(String, Went),
    #[serde(skip)]
    Downloaded(Result<(), Failure>),
    #[serde(skip)]
    Wanted,
    #[serde(skip)]
    Asked(Asked),
    #[serde(skip)]
    Answered(u64, String, Option<Box<Found>>),
    #[serde(skip)]
    Picked(Run),
    #[serde(skip)]
    Ran(u64, String, Went),
}

pub(crate) fn limit(env: &Env) -> usize {
    match env.setting::<u64>("resultLimit") {
        20 => 20,
        100 => 100,
        _ => 50,
    }
}

fn wanted(env: &Env) -> Wanted {
    Wanted { everything: env.setting("everythingPath"), es: env.setting("esPath") }
}

fn asked_for(env: &Env, query: String, limit: usize, after_ms: u64, timeout_ms: u64) -> Ask {
    Ask {
        query,
        limit,
        timeout_ms,
        after_ms,
        system: env.system().to_owned(),
        scope: Scope::of(&env.setting::<String>("macScope")),
        wanted: wanted(env),
    }
}

impl FileSearch {
    fn halt(&mut self) {
        if let Some(halt) = self.searching.take() {
            halt.stop();
        }
    }

    fn look_up(&mut self, after_ms: u64, cx: &mut Cx<Act>) {
        self.halt();
        if self.query.is_empty() {
            self.shown = Found::default();
            return;
        }
        let halt = Halt::default();
        let ask = asked_for(cx, self.query.clone(), limit(cx), after_ms, PAGE_TIMEOUT_MS);
        let work = halt.guard(search(Services::of(cx), ask, self.tools.clone()));
        cx.run(work, |found| Act::Found(found.map(Box::new)));
        self.searching = Some(halt);
    }

    fn set_query(&mut self, query: String, after_ms: u64, cx: &mut Cx<Act>) {
        if query == self.query {
            return;
        }
        self.query = query;
        self.notice = None;
        self.remember(cx);
        self.look_up(after_ms, cx);
    }

    fn remember(&mut self, env: &Env) {
        self.remembered = if env.setting::<bool>("rememberQuery") { self.query.clone() } else { String::new() };
    }

    fn put(&self, text: &str, cx: &mut Cx<Act>) {
        let Some(surface) = cx.surface().cloned().or_else(|| self.seen.clone()) else { return };
        let edit = if text.is_empty() { Edit::Clear } else { Edit::Set(text.to_owned()) };
        cx.edit(&surface, page::INPUT, edit);
    }

    fn list_recent(&mut self, cx: &mut Cx<Act>) {
        if !cx.setting::<bool>("showRecent") {
            self.recent.clear();
            return;
        }
        let work = recent::recent(Services::of(cx), self.opened.clone());
        cx.run(work, |(shown, gone)| Act::Recent(shown, gone));
    }

    fn look_for_tools(&mut self, cx: &mut Cx<Act>) {
        self.tools = None;
        self.looked = None;
        if cx.system() != "windows" {
            return;
        }
        let (services, wanted) = (Services::of(cx), wanted(cx));
        cx.run(async move { tools::discover(&services, &wanted).await }, Act::Looked);
    }

    fn gave_out(&self, path: &str) -> bool {
        self.shown.hits.iter().chain(&self.recent).chain(&self.opened).any(|hit| hit.path == path)
    }

    fn hit_of(&self, path: &str) -> Hit {
        let known = self.shown.hits.iter().chain(&self.recent).chain(&self.opened).find(|hit| hit.path == path);
        known.cloned().unwrap_or_else(|| Hit::new(path))
    }

    fn keep_opened(&mut self, path: &str) {
        if self.confirm.as_deref() == Some(path) {
            self.confirm = None;
            self.network.insert(key(path));
        }
        let hit = self.hit_of(path);
        self.opened.retain(|one| one.path != path);
        self.opened.insert(0, hit);
        self.opened.truncate(RECENT);
    }

    fn agreed(&self, path: &str) -> bool {
        self.network.contains(&key(path)) || self.confirm.as_deref() == Some(path)
    }

    fn forget(&mut self, path: &str) {
        self.opened.retain(|one| one.path != path);
        self.recent.retain(|one| one.path != path);
        self.shown.hits.retain(|one| one.path != path);
    }

    fn start_open(&mut self, path: String, query: &str, reveal: bool, cx: &mut Cx<Act>) {
        if query != self.query || !self.gave_out(&path) {
            return;
        }
        self.notice = None;
        let services = Services::of(cx);
        let of = path.clone();
        let then = move |went| Act::Went(of, went);
        match reveal {
            true => cx.run(open::reveal(services, path), then),
            false => {
                let (windows, agreed) = (cx.system() != "macos", self.agreed(&path));
                cx.run(open::open(services, path, windows, agreed), then)
            }
        }
    }

    fn went(&mut self, path: &str, went: Went, cx: &mut Cx<Act>) {
        match went {
            Went::Opened | Went::Revealed => {
                if went == Went::Revealed {
                    self.confirm.take_if(|asked| asked == path);
                }
                self.keep_opened(path);
                if cx.setting::<bool>("autoCollapse") {
                    let island = cx.service::<IslandV1>();
                    cx.send(async move { island.close(Caller::default(), ()).await });
                }
            }
            Went::Ask => {
                self.confirm = Some(path.to_owned());
                self.notice = Some(Notice::Network);
            }
            Went::Gone => {
                self.forget(path);
                self.notice = Some(Notice::Gone);
            }
            Went::Failed(why) => self.notice = Some(Notice::Failed(why)),
        }
    }

    fn keep_long(&mut self, hits: &[Hit]) {
        for hit in hits.iter().take(source::LIMIT) {
            let id = item_id(&hit.path);
            if id == hit.path {
                continue;
            }
            self.long.retain(|(known, _)| *known != id);
            self.long.push((id, hit.path.clone()));
        }
        let over = self.long.len().saturating_sub(LONG_KEPT);
        self.long.drain(..over);
    }

    fn halt_asked(&mut self) {
        if let Some(halt) = self.asked.take() {
            halt.stop();
        }
    }

    fn asked(&mut self, look: Look, cx: &mut Cx<Act>) {
        self.halt_asked();
        let halt = Halt::default();
        let query = normalize_query(&look.text);
        let ask = asked_for(cx, query.clone(), source::LIMIT, source::SETTLE_MS, source::TIMEOUT_MS);
        let work = halt.guard(search(Services::of(cx), ask, self.tools.clone()));
        let id = look.query;
        cx.run(work, move |found| Act::Answered(id, query, found.map(Box::new)));
        self.asked = Some(halt);
    }

    fn keep_tools(&mut self, found: &Found) {
        self.tools = found.tools.clone().filter(|_| found.status == Status::Ok);
    }

    fn picked(&mut self, run: Run, cx: &mut Cx<Act>) {
        let long = run.item.starts_with("long:");
        let path = match long {
            true => self.long.iter().find(|(id, _)| *id == run.item).map(|(_, path)| path.clone()).unwrap_or_default(),
            false => run.item,
        };
        let (id, of) = (run.run, path.clone());
        let (windows, agreed) = (cx.system() != "macos", self.agreed(&path));
        cx.run(open::open(Services::of(cx), path, windows, agreed), move |went| Act::Ran(id, of, went));
    }

    fn ran(&mut self, run: u64, path: &str, went: Went, cx: &mut Cx<Act>) {
        let mut ran = Ran { run, ..Ran::default() };
        match went {
            Went::Opened | Went::Revealed => self.keep_opened(path),
            Went::Ask => {
                self.confirm = Some(path.to_owned());
                ran.message = cx.t("notice.network").to_owned();
            }
            Went::Gone => {
                self.forget(path);
                ran.problem = Some(cx.t("notice.gone").to_owned());
            }
            Went::Failed(why) => ran.problem = Some(cx.tf("notice.failed", &[("why", &why)])),
        }
        source::report(ran, cx);
    }
}

impl Plugin for FileSearch {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.point == Point::Settings { page::settings(self, env) } else { page::page(self, env) }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        if !cx.setting::<bool>("rememberQuery") {
            self.remembered.clear();
        }
        self.query = self.remembered.clone();
        source::register(cx);
        cx.watch(SearchSourceV1::wanted(), (), |()| Act::Wanted);
        cx.watch(SearchSourceV1::asked(), (), Act::Asked);
        cx.watch(SearchSourceV1::run(), (), Act::Picked);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.point == Point::Settings {
            if visible {
                self.notice = None;
                self.look_for_tools(cx);
            }
            return;
        }
        if surface.point != Point::IslandPage || surface.id != PAGE {
            return;
        }
        if visible {
            self.seen = Some(surface.clone());
            self.notice = None;
            let services = Services::of(cx);
            cx.run(async move { tools::known(&services).await.home.unwrap_or_default() }, Act::Home);
            self.list_recent(cx);
            self.look_up(0, cx);
            return;
        }
        self.halt();
        if !cx.setting::<bool>("rememberQuery") {
            self.query.clear();
            self.remembered.clear();
            self.shown = Found::default();
            self.put("", cx);
        }
        self.seen = None;
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.remember(cx);
        self.tools = None;
        if !cx.setting::<bool>("showRecent") {
            self.recent.clear();
        }
        let settings = Surface::new(Point::Settings, "tools");
        if cx.is_visible(&settings) {
            self.look_for_tools(cx);
        }
        if self.seen.as_ref().is_some_and(|page| cx.is_visible(page)) {
            self.list_recent(cx);
            self.look_up(0, cx);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Typed => {
                let query = normalize_query(&cx.value::<String>().unwrap_or_default());
                self.set_query(query, DEBOUNCE_MS, cx);
            }
            Act::Clear => {
                self.set_query(String::new(), 0, cx);
                self.put("", cx);
            }
            Act::Chip(at) => {
                let Some((_, ending)) = page::CHIPS.get(at) else { return };
                let query = if self.query == *ending { String::new() } else { (*ending).to_owned() };
                self.put(&query, cx);
                self.set_query(query, 0, cx);
            }
            Act::Retry => {
                self.tools = None;
                self.look_up(0, cx);
            }
            Act::Look => self.look_for_tools(cx),
            Act::Start => {
                let tools = self.shown.tools.as_ref();
                if let Some(path) = tools.and_then(|tools| tools.everything.path.clone()) {
                    self.notice = None;
                    cx.run(open::launch(Services::of(cx), path), Act::Started);
                }
            }
            Act::Started(Ok(())) => {
                self.tools = None;
                self.look_up(START_WAIT_MS, cx);
            }
            Act::Started(Err(failure)) => self.notice = Some(Notice::Failed(failure.message)),
            Act::Settings => {
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.settings(Caller::default(), IslandSettings::default()).await });
            }
            Act::Download => {
                let shell = cx.service::<ShellIntegrationV1>();
                let target = Open { target: DOWNLOAD.into() };
                cx.run(async move { shell.open(Caller::default(), target).await }, Act::Downloaded);
            }
            Act::Downloaded(done) => self.notice = done.err().map(|failure| Notice::Download(failure.message)),
            Act::Open(path, query) => self.start_open(path, &query, false, cx),
            Act::Reveal(path, query) => self.start_open(path, &query, true, cx),
            Act::Went(path, went) => self.went(&path, went, cx),
            Act::Found(found) => {
                let Some(found) = found.filter(|found| found.query == self.query) else { return };
                self.keep_tools(&found);
                self.searching = None;
                self.shown = *found;
            }
            Act::Recent(shown, gone) => {
                self.recent = shown;
                self.opened.retain(|hit| !gone.contains(&hit.path));
            }
            Act::Home(home) => self.home = home,
            Act::Looked(tools) => self.looked = Some(tools),
            Act::Wanted => source::register(cx),
            Act::Asked(Asked::Look(look)) if look.is_for(source::ME, source::SOURCE) => self.asked(look, cx),
            Act::Asked(_) => self.halt_asked(),
            Act::Answered(id, query, found) => {
                let Some(found) = found else { return };
                self.keep_tools(&found);
                self.keep_long(&found.hits);
                let items = source::found(&found.hits, &query, cx.system() == "windows");
                source::answer(id, items, cx);
            }
            Act::Picked(run) if run.is_for(source::ME, source::SOURCE) => self.picked(run, cx),
            Act::Picked(_) => {}
            Act::Ran(run, path, went) => self.ran(run, &path, went, cx),
        }
    }

    fn stop(&mut self, _: &mut Cx<Act>) {
        self.halt();
        self.halt_asked();
    }
}

export!(FileSearch);

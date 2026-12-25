pub mod book;
pub mod icons;
pub mod matching;
pub mod mine;
pub mod own;
mod page;
pub mod rank;
pub mod serve;
pub mod store;

use std::sync::Arc;

use fuyu_contracts_island::{IslandV1, Open};
use fuyu_contracts_plugins::commands::{Command, CommandsV1, Plugin as Installed};
use fuyu_contracts_search::search::{SHOWN, SearchV1};
use fuyu_contracts_search::source::{Asked, Look, Run, SearchSourceV1, Stop};
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts};
use fuyu_system_base::blob::Id;
use fuyu_system_base::timer::{TimerV1, Wait};
use fuyu_system_data::db::DbV1;
use fuyu_system_data::text::TextV1;
use fuyu_system_desktop::apps::{AppsV1, Installed as App};
use fuyu_system_image::image::{IconOf, Output};
use fuyu_system_integration::shell::{Open as Address, ShellIntegrationV1};
use serde::{Deserialize, Serialize};

use crate::book::{Book, Shared, lock};
use crate::icons::{HeldV1, Icons, PicturesV1, SIDE};
use crate::mine::{Fallback, Pin, Place};
use crate::own::Runners;
use crate::rank::{Input, Shown, rank, read};
use crate::serve::{Server, Services, Went, short};
use crate::store::Loaded;

pub const PLUGIN_ID: &str = "@fuyu/search";
pub const PAGE: &str = "main";
pub const INPUT: &str = "search";
pub const LIST: &str = "results";
pub const PAUSE_MS: u64 = 80;

const JUST_OPENED_MS: u64 = 500;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Failed(String),
    Said(String),
    Full,
    FallbacksFull,
    Added(String),
    Removed(String),
    Restored,
    SetAside,
    NotOpened,
    NotSaved,
}

#[derive(Default)]
pub struct Screen {
    pub text: String,
    pub input: Input,
    pub question: Option<u64>,
    pub shown: Vec<Shown>,
    pub notice: Option<Notice>,
    running: bool,
    since: u64,
    turn: u64,
    quiet: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Search {
    #[serde(skip)]
    pub book: Shared,
    #[serde(skip)]
    pub screen: Screen,
    #[serde(skip)]
    pub icons: Icons,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Typed,
    Enter,
    Clear,
    Do(Place, String),
    Pin(Place),
    Shift(Place, bool),
    Fall(Place),
    Resort(String),
    DropResort(String),
    Restore,
    #[serde(skip)]
    Loaded(Result<Loaded, Failure>),
    #[serde(skip)]
    Plugins(u64, Vec<Installed>),
    #[serde(skip)]
    Commands(Vec<Command>),
    #[serde(skip)]
    Apps(Vec<App>),
    #[serde(skip)]
    CommandsChanged,
    #[serde(skip)]
    AppsChanged,
    #[serde(skip)]
    Listed,
    #[serde(skip)]
    Ask(u64),
    #[serde(skip)]
    Paused(u64, Option<u64>),
    #[serde(skip)]
    Icon(u64, String, Option<u64>),
    #[serde(skip)]
    Late(u64, u32),
    #[serde(skip)]
    Answered(u64),
    #[serde(skip)]
    Stopped(u64),
    #[serde(skip)]
    Tell(Run),
    #[serde(skip)]
    Used(Place),
    #[serde(skip)]
    Went(Place, Result<Went, Failure>),
    #[serde(skip)]
    Opened(Result<(), Failure>),
    #[serde(skip)]
    Browsed(Result<(), Failure>),
    #[serde(skip)]
    OpenWith(String),
    #[serde(skip)]
    Saved(Result<(), Failure>),
    #[serde(skip)]
    Woken,
}

fn now(env: &Env) -> i64 {
    i64::try_from(env.now_ms()).unwrap_or(i64::MAX)
}

fn here() -> Surface {
    Surface::page(PAGE)
}

pub(crate) fn resorts(book: &Book, screen: &Screen) -> Vec<Fallback> {
    if screen.input.text.is_empty() || screen.input.is_scoped() {
        return Vec::new();
    }
    book.fallbacks.list().into_iter().filter(Fallback::shows).collect()
}

impl Search {
    fn server(&self, cx: &Cx<Act>) -> Server {
        let runners = Runners { commands: cx.service::<CommandsV1>(), apps: cx.service::<AppsV1>() };
        let services = Services { text: cx.service::<TextV1>(), timer: cx.service::<TimerV1>(), runners };
        Server { book: Arc::clone(&self.book), services, handle: cx.handle() }
    }

    fn save(&self, cx: &mut Cx<Act>) {
        {
            let mut book = lock(&self.book);
            if book.loaded && book.db.is_none() {
                book.writes.clear();
            }
            if book.writes.is_empty() {
                return;
            }
        }
        cx.run(store::flush(Arc::clone(&self.book), cx.service::<DbV1>()), Act::Saved);
    }

    fn write(&self, key: &str, cx: &mut Cx<Act>) {
        {
            let mut book = lock(&self.book);
            let body = match key {
                store::USES => book.uses.write(),
                store::PINS => book.pins.write(),
                _ => book.fallbacks.write(),
            };
            book.writes.push_back(store::mine(key, body));
        }
        self.save(cx);
    }

    fn list_commands(&self, cx: &mut Cx<Act>) {
        let asked_at = lock(&self.book).number();
        let commands = cx.service::<CommandsV1>();
        cx.run(async move { commands.plugins(Caller::default(), ()).await }, move |found| match found {
            Ok(plugins) => Act::Plugins(asked_at, plugins),
            Err(_) => Act::Woken,
        });
        let commands = cx.service::<CommandsV1>();
        cx.run(async move { commands.list(Caller::default(), ()).await }, |found| found.map_or(Act::Woken, Act::Commands));
    }

    fn list_apps(cx: &mut Cx<Act>) {
        let apps = cx.service::<AppsV1>();
        cx.run(async move { apps.installed(Caller::default(), ()).await }, |found| found.map_or(Act::Woken, Act::Apps));
    }

    fn loaded(&mut self, loaded: Result<Loaded, Failure>, cx: &mut Cx<Act>) {
        let mut wanted = true;
        {
            let mut book = lock(&self.book);
            book.loaded = true;
            match loaded {
                Ok(loaded) => {
                    book.db = Some(loaded.db);
                    book.sources = loaded.sources;
                    book.uses = loaded.uses;
                    book.pins = loaded.pins;
                    book.fallbacks = loaded.fallbacks;
                    book.writes.extend(loaded.writes);
                    wanted = book.sources.iter().all(|kept| own::is_own(&kept.who));
                    self.screen.notice = loaded.set_aside.map(|_| Notice::SetAside);
                }
                Err(failure) => {
                    eprintln!("the search file could not be opened: {}", failure.code);
                    self.screen.notice = Some(Notice::NotOpened);
                }
            }
        }
        if wanted {
            cx.publish(SearchSourceV1::wanted(), &());
        }
        self.save(cx);
        self.list_commands(cx);
        Self::list_apps(cx);
        self.look(cx);
    }

    fn drop_question(&mut self, cx: &mut Cx<Act>) {
        let Some(number) = self.screen.question.take() else { return };
        let question = lock(&self.book).questions.remove(&number);
        if question.is_some_and(|question| question.asked && question.is_open()) {
            cx.publish(SearchSourceV1::asked(), &Asked::Stop(Stop { query: number }));
        }
    }

    fn show(&mut self, env: &Env) {
        let book = lock(&self.book);
        let question = self.screen.question.and_then(|number| book.questions.get(&number));
        let found = question.map_or(&[][..], |question| &question.found);
        self.screen.shown = rank(&book, &self.screen.input, found, now(env), SHOWN as usize);
    }

    fn look(&mut self, cx: &mut Cx<Act>) {
        self.drop_question(cx);
        {
            let mut book = lock(&self.book);
            self.screen.input = read(&book, &short(&self.screen.text));
            let input = &self.screen.input;
            if input.keyword.is_none() {
                self.screen.question = book.begin(&input.text, input.only.as_ref());
            }
        }
        self.show(cx);
        self.screen.turn += 1;
        let (turn, question) = (self.screen.turn, self.screen.question);
        self.screen.quiet = question.is_none() && !self.icons.lacks(&self.seen());
        if !self.screen.quiet {
            let timer = cx.service::<TimerV1>();
            let pause = async move { timer.wait(Caller::default(), Wait { millis: PAUSE_MS }).await };
            cx.run(pause, move |_| Act::Paused(turn, question));
        }
    }

    fn seen(&self) -> Vec<String> {
        let book = lock(&self.book);
        let resorts = resorts(&book, &self.screen);
        let resorts = resorts.iter().filter_map(|one| if let Fallback::Entry { place, .. } = one { Some(place) } else { None });
        let pins = book.pins.0.iter().map(|pin| &pin.place).filter(|_| self.screen.input.is_blank());
        let places = self.screen.shown.iter().map(|shown| &shown.place).chain(resorts).chain(pins);
        places.filter_map(own::path_of).map(str::to_owned).collect()
    }

    fn fetch_icons(&mut self, cx: &mut Cx<Act>) {
        if !self.screen.quiet || !cx.is_visible(&here()) {
            return;
        }
        let turn = self.icons.turn();
        for path in self.icons.next(&self.seen()) {
            let image = cx.service::<PicturesV1>();
            let request = IconOf { path: path.clone(), side: SIDE, output: Output::Blob };
            let work = async move { image.icon_of(Caller::default(), request).await };
            cx.run(work, move |made| Act::Icon(turn, path, made.ok().and_then(|made| made.blob)));
        }
    }

    fn let_go(blobs: Vec<u64>, cx: &mut Cx<Act>) {
        for id in blobs {
            let blob = cx.service::<HeldV1>();
            cx.send(async move { blob.release(Caller::default(), Id { id }).await.map(drop) });
        }
    }

    fn typed(&mut self, text: String, cx: &mut Cx<Act>) {
        if text != self.screen.text {
            self.screen.text = text;
            self.screen.notice = None;
            self.look(cx);
        }
    }

    fn set_text(&mut self, text: &str, cx: &mut Cx<Act>) {
        let edit = if text.is_empty() { Edit::Clear } else { Edit::Set(text.to_owned()) };
        cx.edit(&here(), INPUT, edit);
        self.typed(text.to_owned(), cx);
    }

    fn ask(&mut self, number: u64, cx: &mut Cx<Act>) {
        let look = {
            let mut book = lock(&self.book);
            let Some(question) = book.questions.get_mut(&number).filter(|question| !question.asked) else { return };
            question.asked = true;
            let who = question.pending.iter().map(|(who, _)| who.clone()).collect();
            let mut waits: Vec<u32> = question.pending.iter().map(|(_, wait)| *wait).collect();
            waits.sort_unstable();
            waits.dedup();
            (Look { query: number, text: question.text.clone(), who }, waits)
        };
        cx.publish(SearchSourceV1::asked(), &Asked::Look(look.0));
        for wait_ms in look.1 {
            let timer = cx.service::<TimerV1>();
            let wait = async move { timer.wait(Caller::default(), Wait { millis: u64::from(wait_ms) }).await };
            cx.run(wait, move |over| if over.is_ok() { Act::Late(number, wait_ms) } else { Act::Woken });
        }
    }

    fn answered(&mut self, number: u64, cx: &mut Cx<Act>) {
        let given_up = lock(&self.book).questions.get(&number).is_some_and(|question| question.late && !question.is_open());
        if given_up {
            cx.publish(SearchSourceV1::asked(), &Asked::Stop(Stop { query: number }));
        }
        if self.screen.question == Some(number) {
            self.show(cx);
            self.fetch_icons(cx);
        }
    }

    fn run(&mut self, place: Place, action: String, cx: &mut Cx<Act>) {
        if self.screen.running {
            return;
        }
        self.screen.running = true;
        self.screen.notice = None;
        let title = {
            let book = lock(&self.book);
            let shown = self.screen.shown.iter().find(|shown| shown.place == place).map(|shown| shown.item.title.clone());
            let kept = || book.item(&place).map(|item| item.title.clone());
            let pinned = || book.pins.0.iter().find(|pin| pin.place == place).map(|pin| pin.title.clone());
            shown.or_else(kept).or_else(pinned).unwrap_or_default()
        };
        let (server, text, to) = (self.server(cx), self.screen.input.text.clone(), place.clone());
        cx.run(async move { server.go(&to, &title, &action, &text).await }, move |went| Act::Went(place, went));
    }

    fn used(&mut self, place: &Place, cx: &mut Cx<Act>) {
        lock(&self.book).uses.note(place, now(cx));
        self.write(store::USES, cx);
    }

    fn went(&mut self, place: &Place, went: Result<Went, Failure>, cx: &mut Cx<Act>) {
        self.screen.running = false;
        let went = match went {
            Ok(went) => went,
            Err(failure) => {
                let why = match failure.code.as_str() {
                    Failure::TIMEOUT => cx.t("why.timeout").to_owned(),
                    Failure::NOT_FOUND => cx.t("why.gone").to_owned(),
                    _ => failure.message,
                };
                self.screen.notice = Some(Notice::Failed(why));
                return;
            }
        };
        self.used(place, cx);
        if !went.ran.message.is_empty() {
            self.screen.notice = Some(Notice::Said(went.ran.message.chars().take(120).collect()));
            return;
        }
        if went.ran.keep_open {
            return;
        }
        self.set_text("", cx);
        self.show(cx);
        if !went.ran.page.is_empty() {
            Self::open(format!("{}/{}", place.who.plugin, went.ran.page), cx);
        } else if !went.opened {
            Self::fold(cx);
        }
    }

    fn open(page: String, cx: &mut Cx<Act>) {
        let island = cx.service::<IslandV1>();
        cx.run(async move { island.open(Caller::default(), Open { page }).await }, Act::Opened);
    }

    fn fold(cx: &mut Cx<Act>) {
        let island = cx.service::<IslandV1>();
        cx.send(async move { island.close(Caller::default(), ()).await });
    }

    fn pin(&mut self, place: Place, cx: &mut Cx<Act>) {
        let fits = {
            let mut book = lock(&self.book);
            if book.pins.has(&place) {
                book.pins.remove(&place);
                true
            } else {
                let shown = self.screen.shown.iter().find(|shown| shown.place == place);
                let Some(shown) = shown else { return };
                book.pins.put(Pin::of(place, &shown.item, now(cx)))
            }
        };
        self.screen.notice = (!fits).then_some(Notice::Full);
        self.write(store::PINS, cx);
    }

    fn fall(&mut self, place: Place, cx: &mut Cx<Act>) {
        let Some(shown) = self.screen.shown.iter().find(|shown| shown.place == place) else { return };
        let title = shown.item.title.clone();
        let added = lock(&self.book).fallbacks.toggle(place, &shown.item);
        self.screen.notice = Some(match added {
            Some(true) => Notice::Added(title),
            Some(false) => Notice::Removed(title),
            None => Notice::FallbacksFull,
        });
        self.write(store::FALLBACKS, cx);
    }

    fn resort(&mut self, key: &str, cx: &mut Cx<Act>) {
        let found = lock(&self.book).fallbacks.list().into_iter().find(|one| one.key() == key);
        let Some(found) = found else { return };
        if let Some(target) = found.address(&self.screen.input.text) {
            let shell = cx.service::<ShellIntegrationV1>();
            cx.run(async move { shell.open(Caller::default(), Address { target }).await }, Act::Browsed);
        } else if let Fallback::Entry { place, .. } = found {
            self.run(place, String::new(), cx);
        }
    }

    fn drop_resort(&mut self, key: &str, cx: &mut Cx<Act>) {
        let Some(gone) = lock(&self.book).fallbacks.remove(key) else { return };
        let title = match gone {
            Fallback::Builtin { .. } => cx.tf("fallback.web", &[("text", &self.screen.input.text)]),
            Fallback::Entry { title, .. } | Fallback::Url { title, .. } => title,
        };
        self.screen.notice = Some(Notice::Removed(title));
        self.write(store::FALLBACKS, cx);
    }

    fn enter(&mut self, text: Option<String>, cx: &mut Cx<Act>) {
        if let Some(text) = text {
            self.typed(text, cx);
        }
        if let Some(first) = self.screen.shown.first() {
            self.run(first.place.clone(), String::new(), cx);
        } else {
            let first = resorts(&lock(&self.book), &self.screen).first().map(Fallback::key);
            if let Some(key) = first {
                self.resort(&key, cx);
            }
        }
    }

    fn put_own(&self, id: &str, items: fuyu_contracts_search::source::Items, cx: &mut Cx<Act>) {
        let title = cx.t(if id == own::APPS { "source.apps" } else { "source.commands" });
        let work = self.server(cx).put_own(own::source(id, title), items);
        cx.send(work);
    }
}

impl Plugin for Search {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        page::page(&lock(&self.book), &self.icons, &self.screen, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        let server = Arc::new(self.server(cx));
        cx.provide::<SearchSourceV1>(server.clone());
        cx.provide::<SearchV1>(server);
        cx.watch(CommandsV1::changed(), (), |()| Act::CommandsChanged);
        cx.watch(AppsV1::changed(), (), |()| Act::AppsChanged);
        cx.run(store::open(cx.service::<DbV1>(), cx.service::<TextV1>()), Act::Loaded);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command != "open" {
            return;
        }
        if cx.is_visible(&here()) && cx.now_ms().saturating_sub(self.screen.since) > JUST_OPENED_MS {
            Self::fold(cx);
        }
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if *surface != here() {
            return;
        }
        if visible {
            self.screen.since = cx.now_ms();
            self.look(cx);
        } else {
            self.drop_question(cx);
            self.screen.notice = None;
            self.screen.turn += 1;
            self.screen.quiet = false;
        }
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        Self::let_go(self.icons.clear(), cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Typed => self.typed(cx.value().unwrap_or_default(), cx),
            Act::Enter => self.enter(cx.value(), cx),
            Act::Clear => self.set_text("", cx),
            Act::Do(place, action) => self.run(place, action, cx),
            Act::Pin(place) => self.pin(place, cx),
            Act::Shift(place, left) => {
                lock(&self.book).pins.shift(&place, left);
                self.write(store::PINS, cx);
            }
            Act::Fall(place) => self.fall(place, cx),
            Act::Resort(key) => self.resort(&key, cx),
            Act::DropResort(key) => self.drop_resort(&key, cx),
            Act::Restore => {
                lock(&self.book).fallbacks.restore();
                self.screen.notice = Some(Notice::Restored);
                self.write(store::FALLBACKS, cx);
            }
            Act::Loaded(loaded) => self.loaded(loaded, cx),
            Act::Plugins(asked_at, plugins) => {
                lock(&self.book).set_plugins(plugins, asked_at);
                cx.post(Act::Listed);
            }
            Act::Commands(list) => self.put_own(own::COMMANDS, own::commands(list), cx),
            Act::Apps(list) => self.put_own(own::APPS, own::apps(list), cx),
            Act::AppsChanged => {
                Self::let_go(self.icons.clear(), cx);
                self.fetch_icons(cx);
                if lock(&self.book).loaded {
                    Self::list_apps(cx);
                }
            }
            Act::CommandsChanged if lock(&self.book).loaded => self.list_commands(cx),
            Act::CommandsChanged | Act::Woken | Act::Saved(Ok(())) => {}
            Act::Saved(Err(failure)) => {
                eprintln!("the search file could not be written: {}", failure.code);
                self.screen.notice = Some(Notice::NotSaved);
            }
            Act::Listed => {
                self.show(cx);
                self.fetch_icons(cx);
                self.save(cx);
                cx.publish(SearchV1::changed(), &());
            }
            Act::Ask(number) => self.ask(number, cx),
            Act::Paused(turn, question) => {
                if let Some(number) = question {
                    self.ask(number, cx);
                }
                if turn == self.screen.turn {
                    self.screen.quiet = true;
                    self.fetch_icons(cx);
                }
            }
            Act::Icon(turn, path, blob) => {
                let gone = self.icons.keep(turn, path, blob, &self.seen());
                Self::let_go(gone, cx);
                self.fetch_icons(cx);
            }
            Act::Late(number, wait_ms) => {
                lock(&self.book).late(number, wait_ms);
                self.answered(number, cx);
            }
            Act::Answered(number) => self.answered(number, cx),
            Act::Stopped(number) => cx.publish(SearchSourceV1::asked(), &Asked::Stop(Stop { query: number })),
            Act::Tell(run) => cx.publish(SearchSourceV1::run(), &run),
            Act::Used(place) => self.used(&place, cx),
            Act::Went(place, went) => self.went(&place, went, cx),
            Act::Browsed(Ok(())) => {
                self.set_text("", cx);
                Self::fold(cx);
            }
            Act::Opened(Ok(())) => {}
            Act::Browsed(Err(failure)) | Act::Opened(Err(failure)) => self.screen.notice = Some(Notice::Failed(failure.message)),
            Act::OpenWith(text) => {
                if !text.is_empty() {
                    self.set_text(&text, cx);
                }
                Self::open(PAGE.to_owned(), cx);
            }
        }
    }
}

fuyu_plugin::export!(Search);

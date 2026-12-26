pub mod load;
pub mod model;
pub mod page;
pub mod parse;
pub mod source;

use fuyu_contracts_island::IslandV1;
use fuyu_contracts_search::source::{Asked, Look, Ran, Run, SearchSourceV1};
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::view::Row;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts, export};
use fuyu_system_base::timer::{Pace, TimerV1};
use fuyu_system_data::fs::FsV1;
use fuyu_system_input::clipboard::{ClipboardV1, Content, Write};
use fuyu_system_integration::shell::{Open, ShellIntegrationV1};
use serde::{Deserialize, Serialize};

use crate::load::{FileCache, Halt, Loaded, load_bookmarks, search_paced};
use crate::model::{Bookmark, Fitted, fit_and_group, markdown_link, search_indices};

const AFRESH_BYTES: usize = 4 * 1024 * 1024;
const PACED_SEARCH_THRESHOLD: usize = 2_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Gone,
    OpenFailed(String),
    CopyFailed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastItem {
    pub id: String,
    pub markdown: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmarks {
    #[serde(skip)]
    pub query: String,
    #[serde(skip)]
    pub bookmarks: Vec<Bookmark>,
    #[serde(skip)]
    pub fitted: Fitted,
    #[serde(skip)]
    pub detail: Option<String>,
    #[serde(skip)]
    pub files_found: usize,
    #[serde(skip)]
    pub files_failed: usize,
    #[serde(skip)]
    pub loading: bool,
    #[serde(skip)]
    pub loaded_once: bool,
    #[serde(skip)]
    pub notice: Option<Notice>,
    #[serde(skip)]
    pub toast: Option<ToastItem>,
    #[serde(skip)]
    toast_seq: u64,
    #[serde(skip)]
    cache: FileCache,
    #[serde(skip)]
    large_load: bool,
    #[serde(skip)]
    seen: Option<Surface>,
    #[serde(skip)]
    loading_halt: Option<Halt>,
    #[serde(skip)]
    search_halt: Option<Halt>,
    #[serde(skip)]
    search_seq: u64,
    #[serde(skip)]
    asked_halt: Option<(u64, Halt)>,
}

#[derive(Debug)]
pub struct SearchAnswer {
    pub loaded: Loaded,
    pub ranked: Vec<(usize, u32)>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Typed,
    Clear,
    Refresh,
    Open(String),
    Details(String),
    Back,
    CopyUrl(String),
    CopyMarkdown(String),
    ToastGone,
    #[serde(skip)]
    Loaded(Option<Box<Loaded>>),
    #[serde(skip)]
    Searched(u64, Option<Fitted>),
    #[serde(skip)]
    Opened(Result<(), Failure>),
    #[serde(skip)]
    Copied(bool, Result<(), Failure>),
    #[serde(skip)]
    Wanted,
    #[serde(skip)]
    Asked(Asked),
    #[serde(skip)]
    Answered(u64, String, Option<Box<SearchAnswer>>),
    #[serde(skip)]
    Picked(Run),
    #[serde(skip)]
    PickedLoaded(Run, Box<Loaded>),
    #[serde(skip)]
    RanOpen(u64, Result<(), Failure>),
    #[serde(skip)]
    RanCopy(u64, bool, Result<(), Failure>),
}

impl Bookmarks {
    pub fn selected_detail(&self) -> Option<&Bookmark> {
        let id = self.detail.as_deref()?;
        self.bookmarks.iter().find(|bookmark| bookmark.id == id)
    }

    fn find(&self, id: &str) -> Option<&Bookmark> {
        self.bookmarks.iter().find(|bookmark| bookmark.id == id)
    }

    fn halt_loading(&mut self) {
        if let Some(halt) = self.loading_halt.take() {
            halt.stop();
        }
    }

    fn halt_search(&mut self) {
        if let Some(halt) = self.search_halt.take() {
            halt.stop();
        }
    }

    fn halt_asked(&mut self, only: Option<u64>) {
        let matches = only.is_none_or(|id| self.asked_halt.as_ref().is_some_and(|(cur, _)| *cur == id));
        if matches && let Some((_, halt)) = self.asked_halt.take() {
            halt.stop();
        }
    }

    fn apply_loaded(&mut self, loaded: Loaded, cx: &mut Cx<Act>) {
        if loaded.bytes_read >= AFRESH_BYTES {
            self.large_load = true;
        }
        self.files_found = loaded.files_found;
        self.files_failed = loaded.files_failed;
        if self.bookmarks != loaded.bookmarks {
            self.fitted = Fitted::default();
        }
        self.bookmarks = loaded.bookmarks;
        self.cache = loaded.cache;
        self.loaded_once = true;
        if let Some(id) = self.detail.as_deref()
            && !self.bookmarks.iter().any(|bookmark| bookmark.id == id)
        {
            self.detail = None;
        }
        self.recompute(cx);
    }

    fn notify_rows(&self, cx: &mut Cx<Act>) {
        if let Some(surface) = &self.seen {
            cx.rows_changed(surface, page::LIST);
        }
    }

    fn recompute(&mut self, cx: &mut Cx<Act>) {
        self.halt_search();
        self.search_seq += 1;
        if self.bookmarks.len() <= PACED_SEARCH_THRESHOLD {
            let ranked = search_indices(&self.bookmarks, &self.query);
            self.fitted = fit_and_group(&self.bookmarks, &ranked);
            self.notify_rows(cx);
            return;
        }
        let halt = Halt::default();
        let bookmarks = self.bookmarks.clone();
        let query = self.query.clone();
        let timer = cx.service::<TimerV1>();
        let work = halt.guard(async move {
            let mut pace = Pace::new(timer);
            let ranked = search_paced(&bookmarks, &query, &mut pace).await;
            fit_and_group(&bookmarks, &ranked)
        });
        let seq = self.search_seq;
        cx.run(work, move |fitted| Act::Searched(seq, fitted));
        self.search_halt = Some(halt);
    }

    fn refresh(&mut self, cx: &mut Cx<Act>) {
        self.halt_loading();
        self.loading = true;
        self.notice = None;
        let halt = Halt::default();
        let fs = cx.service::<FsV1>();
        let timer = cx.service::<TimerV1>();
        let system = cx.system().to_owned();
        let cache = self.cache.clone();
        let work = halt.guard(load_bookmarks(fs, timer, system, cache));
        cx.run(work, |loaded| Act::Loaded(loaded.map(Box::new)));
        self.loading_halt = Some(halt);
    }

    fn put_input(&self, text: &str, cx: &mut Cx<Act>) {
        let Some(surface) = cx.surface().cloned().or_else(|| self.seen.clone()) else {
            return;
        };
        let edit = if text.is_empty() { Edit::Clear } else { Edit::Set(text.to_owned()) };
        cx.edit(&surface, page::INPUT, edit);
    }

    fn open_bookmark(&mut self, id: &str, cx: &mut Cx<Act>) {
        let Some(url) = self.find(id).map(|bookmark| bookmark.url.clone()) else {
            self.notice = Some(Notice::Gone);
            return;
        };
        self.notice = None;
        let shell = cx.service::<ShellIntegrationV1>();
        cx.run(async move { shell.open(Caller::default(), Open { target: url }).await }, Act::Opened);
    }

    fn copy_bookmark(&mut self, id: &str, markdown: bool, cx: &mut Cx<Act>) {
        let Some(text) = self.find(id).map(|bookmark| if markdown { markdown_link(bookmark) } else { bookmark.url.clone() }) else {
            self.notice = Some(Notice::Gone);
            return;
        };
        self.notice = None;
        let clipboard = cx.service::<ClipboardV1>();
        let req = Write { content: Content::text(text), unrecorded: false };
        cx.run(async move { clipboard.write(Caller::default(), req).await }, move |res| Act::Copied(markdown, res));
    }

    fn asked(&mut self, look: Look, cx: &mut Cx<Act>) {
        self.halt_asked(None);
        let halt = Halt::default();
        let fs = cx.service::<FsV1>();
        let timer = cx.service::<TimerV1>();
        let system = cx.system().to_owned();
        let cache = self.cache.clone();
        let query_id = look.query;
        let text = look.text;
        let search_text = text.clone();
        let work = halt.guard(async move {
            let loaded = load_bookmarks(fs, timer.clone(), system, cache).await;
            let mut pace = Pace::new(timer);
            let ranked = search_paced(&loaded.bookmarks, &search_text, &mut pace).await;
            SearchAnswer { loaded, ranked }
        });
        cx.run(work, move |res| Act::Answered(query_id, text, res.map(Box::new)));
        self.asked_halt = Some((query_id, halt));
    }

    fn answer_loaded(&mut self, query_id: u64, text: &str, loaded: Loaded, ranked: &[(usize, u32)], cx: &mut Cx<Act>) {
        self.apply_loaded(loaded, cx);
        let problem = if self.files_found > 0 && self.files_failed >= self.files_found && self.bookmarks.is_empty() {
            Some(cx.t("state.readError").to_owned())
        } else {
            None
        };
        let items = source::found(&self.bookmarks, ranked, text);
        source::answer(query_id, items, problem, cx);
    }

    fn run_picked(&mut self, run: Run, cx: &mut Cx<Act>) {
        let Some(bookmark) = self.find(&run.item).cloned() else {
            let ran = Ran { run: run.run, problem: Some(cx.t("notice.gone").to_owned()), ..Ran::default() };
            source::report(ran, cx);
            return;
        };
        match run.action.as_str() {
            source::ACTION_DETAILS => {
                self.detail = Some(bookmark.id);
                let ran = Ran { run: run.run, page: page::PAGE.into(), ..Ran::default() };
                source::report(ran, cx);
            }
            source::ACTION_COPY_URL => {
                let clipboard = cx.service::<ClipboardV1>();
                let req = Write { content: Content::text(bookmark.url), unrecorded: false };
                let id = run.run;
                cx.run(async move { clipboard.write(Caller::default(), req).await }, move |res| Act::RanCopy(id, false, res));
            }
            source::ACTION_COPY_MARKDOWN => {
                let clipboard = cx.service::<ClipboardV1>();
                let req = Write { content: Content::text(markdown_link(&bookmark)), unrecorded: false };
                let id = run.run;
                cx.run(async move { clipboard.write(Caller::default(), req).await }, move |res| Act::RanCopy(id, true, res));
            }
            _ => {
                let shell = cx.service::<ShellIntegrationV1>();
                let target = Open { target: bookmark.url };
                let id = run.run;
                cx.run(async move { shell.open(Caller::default(), target).await }, move |res| Act::RanOpen(id, res));
            }
        }
    }

    fn picked(&mut self, run: Run, cx: &mut Cx<Act>) {
        if self.loaded_once && self.find(&run.item).is_some() {
            self.run_picked(run, cx);
            return;
        }
        let fs = cx.service::<FsV1>();
        let timer = cx.service::<TimerV1>();
        let system = cx.system().to_owned();
        let cache = self.cache.clone();
        cx.run(load_bookmarks(fs, timer, system, cache), move |loaded| Act::PickedLoaded(run, Box::new(loaded)));
    }
}

impl Plugin for Bookmarks {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn start(&mut self, cx: &mut Cx<Act>) {
        source::register(cx);
        cx.watch(SearchSourceV1::wanted(), (), |()| Act::Wanted);
        cx.watch(SearchSourceV1::asked(), (), Act::Asked);
        cx.watch(SearchSourceV1::run(), (), Act::Picked);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.point != Point::IslandPage || surface.id != page::PAGE {
            return;
        }
        if visible {
            self.seen = Some(surface.clone());
            self.notice = None;
            cx.start_afresh(false);
            self.refresh(cx);
            return;
        }
        self.halt_loading();
        self.halt_search();
        self.loading = false;
        self.seen = None;
        if self.large_load {
            cx.start_afresh(true);
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "search" {
            self.detail = None;
            if self.seen.is_some() {
                self.refresh(cx);
            }
        }
    }

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        page::view(self, env)
    }

    fn rows(&self, _surface: &Surface, list: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
        if list == page::LIST { page::rows(self, from, to, env) } else { Vec::new() }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Typed => {
                let next = cx.value::<String>().unwrap_or_default();
                if next != self.query {
                    self.query = next;
                    self.notice = None;
                    self.recompute(cx);
                }
            }
            Act::Clear => {
                self.query.clear();
                self.notice = None;
                self.put_input("", cx);
                self.recompute(cx);
            }
            Act::Refresh => self.refresh(cx),
            Act::Open(id) => self.open_bookmark(&id, cx),
            Act::Details(id) => {
                if self.find(&id).is_some() {
                    self.detail = Some(id);
                    self.notice = None;
                } else {
                    self.notice = Some(Notice::Gone);
                }
            }
            Act::Back => {
                self.detail = None;
                self.notice = None;
            }
            Act::CopyUrl(id) => self.copy_bookmark(&id, false, cx),
            Act::CopyMarkdown(id) => self.copy_bookmark(&id, true, cx),
            Act::ToastGone => {
                let gone_id = cx.value::<String>().unwrap_or_default();
                if self.toast.as_ref().is_some_and(|item| item.id == gone_id) {
                    self.toast = None;
                }
            }
            Act::Loaded(loaded) => {
                let Some(loaded) = loaded else {
                    return;
                };
                self.loading = false;
                self.loading_halt = None;
                self.apply_loaded(*loaded, cx);
            }
            Act::Searched(seq, fitted) => {
                if seq == self.search_seq
                    && let Some(fitted) = fitted
                {
                    self.fitted = fitted;
                    self.search_halt = None;
                    self.notify_rows(cx);
                }
            }
            Act::Opened(Ok(())) => {
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.close(Caller::default(), ()).await });
            }
            Act::Opened(Err(failure)) => {
                self.notice = Some(Notice::OpenFailed(failure.message));
            }
            Act::Copied(markdown, Ok(())) => {
                self.toast_seq += 1;
                self.toast = Some(ToastItem { id: format!("copied-{}", self.toast_seq), markdown });
            }
            Act::Copied(_, Err(failure)) => {
                self.notice = Some(Notice::CopyFailed(failure.message));
            }
            Act::Wanted => source::register(cx),
            Act::Asked(Asked::Look(look)) if look.is_for(source::ME, source::SOURCE) => self.asked(look, cx),
            Act::Asked(Asked::Stop(stop)) => self.halt_asked(Some(stop.query)),
            Act::Asked(_) => {}
            Act::Answered(query_id, text, result) => {
                if self.asked_halt.as_ref().is_some_and(|(cur, _)| *cur == query_id) {
                    self.asked_halt = None;
                }
                if let Some(boxed) = result {
                    let SearchAnswer { loaded, ranked } = *boxed;
                    self.answer_loaded(query_id, &text, loaded, &ranked, cx);
                }
            }
            Act::Picked(run) if run.is_for(source::ME, source::SOURCE) => self.picked(run, cx),
            Act::Picked(_) => {}
            Act::PickedLoaded(run, loaded) => {
                self.apply_loaded(*loaded, cx);
                self.run_picked(run, cx);
            }
            Act::RanOpen(run, result) => {
                let problem = result.err().map(|failure| cx.tf("notice.openFailed", &[("why", &failure.message)]));
                source::report(Ran { run, problem, ..Ran::default() }, cx);
            }
            Act::RanCopy(run, markdown, result) => {
                let ran = match result {
                    Ok(()) => {
                        let key = if markdown { "notice.copiedMarkdown" } else { "notice.copiedUrl" };
                        Ran { run, message: cx.t(key).to_owned(), ..Ran::default() }
                    }
                    Err(failure) => {
                        Ran { run, problem: Some(cx.tf("notice.copyFailed", &[("why", &failure.message)])), ..Ran::default() }
                    }
                };
                source::report(ran, cx);
            }
        }
    }

    fn stop(&mut self, _cx: &mut Cx<Act>) {
        self.halt_loading();
        self.halt_search();
        self.halt_asked(None);
        self.cache.clear();
        self.bookmarks.clear();
        self.fitted = Fitted::default();
    }
}

export!(Bookmarks);

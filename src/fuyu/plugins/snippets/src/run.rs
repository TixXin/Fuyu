use fuyu_contracts_sync::data::{Asked, Offer, Page, SyncDataV1, Written};
use crate::synced;
use std::sync::Arc;

use fuyu_contracts_clipboard::snippets::{Changed, SnippetsV1};
use fuyu_contracts_search::source::{Ran, Run, SearchSourceV1};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Banner, Button, button};
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::blob::{BlobV1, Id as BlobId};
use fuyu_system_base::timer::{After, TimerV1, retry_after};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{Fs, FsV1, KnownDirs, Put, Stat, State};
use fuyu_system_input::clipboard::{Change, Data};
use fuyu_system_integration::shell::{Open, ShellIntegrationV1};
use fuyu_system_legacy::LegacyV1;

use crate::address::{Rules, label, offered, sites};
use crate::book::{Key, Refused, lock};
use crate::{Act, Draft, Notice, Snippets, TAB_LINKS, TAB_PHRASES, find, link, old, store};

pub const BANNER: &str = "link";
const SAVE_TIMER: &str = "save";
const BANNER_MS: u64 = 6_000;
const ANSWER_MS: u64 = 2_000;
const FRESH_MS: i64 = 30_000;
const NAMES: u32 = 100;

fn now(cx: &Cx<Act>) -> i64 {
    i64::try_from(cx.now_ms()).unwrap_or(i64::MAX)
}

async fn save_export(fs: Arc<dyn Fs>, content: String, local_ms: i64) -> Result<String, Failure> {
    let KnownDirs { downloads, .. } = fs.known_dirs(Caller::default(), ()).await?;
    let folder = downloads.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "there is no Downloads folder"))?;
    let folder = folder.replace('\\', "/");
    let folder = folder.trim_end_matches('/');
    for number in 1..=NAMES {
        let path = format!("{folder}/{}", link::file_name(local_ms, number));
        let states = fs.stat(Caller::default(), Stat::new(vec![path.clone()])).await?;
        if states.first().is_some_and(|status| status.state == State::Missing) {
            let put = Put::new(path.clone(), Content::Bytes(Bytes(content.into_bytes())));
            fs.write(Caller::default(), put).await?;
            return Ok(path);
        }
    }
    Err(Failure::new(Failure::BAD_PARAMS, "no free file name"))
}

async fn read_imports(fs: Arc<dyn Fs>, paths: Vec<String>) -> Result<Vec<(String, String)>, Failure> {
    let mut entries = Vec::new();
    for path in paths {
        let path = path.replace('\\', "/");
        let content = old::file(&*fs, &path).await?;
        let content = content.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "the file is gone"))?;
        entries.extend(link::parse(&content));
    }
    Ok(entries)
}

fn refused(refused: Refused) -> Notice {
    Notice::Plain(match refused {
        Refused::Blank => "notice.blank",
        Refused::NotLink => "notice.noAddresses",
        Refused::Full => "notice.fullPhrases",
    })
}

impl Snippets {
    pub(crate) fn handle(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Opened(opened) => self.opened(opened, cx),
            Act::OldRead(found) => self.old_read(found, cx),
            Act::Carried(Err(failure)) => eprintln!("the old choices were not carried over: {}", failure.code),
            Act::Flushed(Err(failure)) => {
                eprintln!("the snippets were not saved: {}", failure.code);
                self.screen.notice = Some(Notice::Plain("notice.notWritten"));
                self.retry_later(cx);
            }
            Act::Due(due) => {
                if due.id == SAVE_TIMER {
                    let work = store::flush(Arc::clone(&self.book), self.services(cx).db);
                    cx.run(work, Act::Flushed);
                }
            }
            Act::Flushed(Ok(())) => {
                self.failures = 0;
                if self.screen.notice == Some(Notice::Plain("notice.notWritten")) {
                    self.screen.notice = None;
                }
            }
            Act::Touched => self.settle(cx),
            Act::Clip(change) => self.clipped(*change, cx),
            Act::Wanted => self.hand_over(cx),
            Act::Offer => Self::offer(cx),
            Act::Synced(asked) => self.synced(*asked, cx),
            Act::Run(run) => self.ran(*run, cx),
            Act::Ran(run, outcome) => {
                let problem = outcome.err().map(|failure| {
                    let key = if failure.is("too-long") { "notice.tooLong" } else { "notice.notOpened" };
                    cx.t(key).to_owned()
                });
                let search = cx.service::<SearchSourceV1>();
                let ran = Ran::new(run).with_problem(problem);
                cx.send(async move { search.ran(Caller::default(), ran).await.map(drop) });
            }
            other => self.pressed(other, cx),
        }
    }

    fn retry_later(&mut self, cx: &mut Cx<Act>) {
        self.failures = self.failures.saturating_add(1);
        let after = After::new(SAVE_TIMER.to_owned(), retry_after(self.failures));
        let timer = cx.service::<TimerV1>();
        cx.send(async move { timer.after(Caller::default(), after).await });
    }

    fn pressed(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Tab => {
                let links = cx.value::<String>().as_deref() == Some(TAB_LINKS);
                self.tab = if links { TAB_LINKS } else { TAB_PHRASES }.to_owned();
                self.screen.notice = None;
            }
            Act::Query => self.screen.query = cx.value().unwrap_or_default(),
            Act::New => self.edit(None),
            Act::Edit(id) => self.edit(Some(id)),
            Act::Title => {
                if let (Some(draft), Some(title)) = (&mut self.screen.draft, cx.value()) {
                    draft.title = title;
                }
            }
            Act::Text => {
                if let (Some(draft), Some(text)) = (&mut self.screen.draft, cx.value()) {
                    draft.text = text;
                }
            }
            Act::Cancel => {
                self.screen.draft = None;
                self.screen.notice = None;
            }
            Act::Save => self.save(cx),
            Act::Copy(id) => {
                let local = cx.local_ms() as i64;
                let work = crate::serve::copy(Arc::clone(&self.book), self.services(cx), id, local);
                cx.run(work, Act::Copied);
            }
            Act::Copied(outcome) => {
                self.screen.notice = Some(match outcome {
                    Ok(()) => Notice::Copied,
                    Err(failure) if failure.is("too-long") => Notice::Plain("notice.tooLong"),
                    Err(_) => Notice::Plain("notice.notCopied"),
                });
            }
            Act::Delete(id) => {
                let at = now(cx);
                if lock(&self.book).delete_phrase(&id, at) {
                    self.screen.notice = None;
                    self.settle(cx);
                }
            }
            Act::Remove(id) => {
                let at = now(cx);
                if lock(&self.book).remove_link(&id, at) {
                    self.screen.notice = None;
                    self.settle(cx);
                }
            }
            Act::Move => {
                let before = cx.value::<Option<String>>().flatten();
                let at = now(cx);
                let moved = cx.row().is_some_and(|id| lock(&self.book).move_link(id, before.as_deref(), at));
                if moved {
                    self.settle(cx);
                }
            }
            Act::Open(id) => {
                let url = lock(&self.book).links.iter().find(|link| link.id == id).map(|link| link.url.clone());
                if let Some(target) = url {
                    self.show(target, cx);
                }
            }
            Act::ShowFolder => {
                let folder = self.screen.exported.as_deref().and_then(|path| path.rsplit_once('/'));
                if let Some(target) = folder.map(|(folder, _)| folder.to_owned()) {
                    self.show(target, cx);
                }
            }
            Act::Shown(Err(failure)) => {
                eprintln!("it was not opened: {}", failure.code);
                self.screen.notice = Some(Notice::Plain("notice.notOpened"));
            }
            Act::Export => {
                let content = {
                    let book = lock(&self.book);
                    if !book.loaded {
                        return;
                    }
                    link::export(&book.links, now(cx))
                };
                let local = cx.local_ms() as i64;
                cx.run(save_export(cx.service::<FsV1>(), content, local), Act::Exported);
            }
            Act::Exported(Ok(path)) => {
                self.screen.exported = Some(path);
                self.screen.notice = None;
            }
            Act::Exported(Err(failure)) => {
                eprintln!("the bookmarks were not exported: {}", failure.code);
                self.screen.notice = Some(Notice::Plain("notice.notExported"));
            }
            Act::Import => {
                if let Some(path) = cx.value::<String>().filter(|path| !path.is_empty()) {
                    cx.run(read_imports(cx.service::<FsV1>(), vec![path]), Act::Imported);
                }
            }
            Act::Drop => {
                let paths = cx.value::<Vec<String>>().unwrap_or_default();
                if !paths.is_empty() {
                    cx.run(read_imports(cx.service::<FsV1>(), paths), Act::Imported);
                }
            }
            Act::Imported(found) => self.imported(found, cx),
            Act::Bookmark => {
                if lock(&self.book).loaded {
                    self.bookmark_offer(cx);
                } else {
                    self.screen.pressed = true;
                }
            }
            _ => {}
        }
    }

    fn edit(&mut self, id: Option<String>) {
        let held = {
            let book = lock(&self.book);
            if !book.loaded {
                return;
            }
            id.and_then(|id| book.phrases.iter().find(|phrase| phrase.id == id).cloned())
        };
        self.screen.drafts += 1;
        self.screen.notice = None;
        let key = self.screen.drafts;
        self.screen.draft = Some(match held {
            Some(phrase) => Draft { id: Some(phrase.id), key, title: phrase.title, text: phrase.text },
            None => Draft { key, ..Draft::default() },
        });
    }

    fn save(&mut self, cx: &mut Cx<Act>) {
        let Some(draft) = &self.screen.draft else {
            return;
        };
        let at = now(cx);
        let saved = lock(&self.book).save_phrase(draft.id.as_deref(), &draft.title, &draft.text, at);
        match saved {
            Ok(_) => {
                self.screen.draft = None;
                self.screen.notice = None;
                self.settle(cx);
            }
            Err(why) => self.screen.notice = Some(refused(why)),
        }
    }

    fn imported(&mut self, found: Result<Vec<(String, String)>, Failure>, cx: &mut Cx<Act>) {
        let entries = match found {
            Ok(entries) => entries,
            Err(failure) => {
                eprintln!("the file was not imported: {}", failure.code);
                self.screen.notice = Some(Notice::Plain("notice.notImported"));
                return;
            }
        };
        if entries.is_empty() {
            self.screen.notice = Some(Notice::NoAddresses);
            return;
        }
        let at = now(cx);
        let added = {
            let mut book = lock(&self.book);
            if !book.loaded {
                return;
            }
            book.add_links(&entries, at)
        };
        self.screen.notice = Some(match added {
            Ok(number) => Notice::Imported(number),
            Err(_) => Notice::Plain("notice.fullLinks"),
        });
        self.settle(cx);
    }

    fn opened(&mut self, opened: Result<store::Loaded, Failure>, cx: &mut Cx<Act>) {
        let loaded = match opened {
            Ok(loaded) => loaded,
            Err(failure) => {
                eprintln!("the snippets could not be read: {}", failure.code);
                self.screen.notice = Some(Notice::Plain("notice.notRead"));
                return;
            }
        };
        let imported = {
            let mut book = lock(&self.book);
            book.db = Some(loaded.db);
            book.load(loaded.rows);
            book.prune(now(cx));
            book.imported
        };
        if let Some(path) = loaded.set_aside {
            let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
            self.screen.notice = Some(Notice::SetAside(name.to_owned()));
        }
        if !imported {
            let services = self.services(cx);
            cx.run(old::fetch(cx.service::<LegacyV1>(), services.db, services.fs), Act::OldRead);
        }
        self.settle(cx);
        if std::mem::take(&mut self.screen.pressed) {
            self.bookmark_offer(cx);
        } else if std::mem::take(&mut self.screen.waiting) {
            self.offer_banner(cx);
        }
    }

    fn old_read(&mut self, found: Option<old::Old>, cx: &mut Cx<Act>) {
        let Some(found) = found else {
            return;
        };
        {
            let mut book = lock(&self.book);
            if book.imported {
                return;
            }
            old::take(&mut book, &found);
            if !found.unread {
                book.imported = true;
                book.dirty.insert(Key::Imported);
            }
        }
        if found.unread {
            self.screen.notice = Some(Notice::Plain("notice.oldUnread"));
        }
        if !found.settings.is_empty() {
            let legacy = cx.service::<LegacyV1>();
            let settings = found.settings;
            cx.run(async move { legacy.adopt_settings(Caller::default(), settings).await }, Act::Carried);
        }
        self.settle(cx);
    }

    pub fn offer(cx: &mut Cx<Act>) {
        for store in synced::STORES {
            let sync = cx.service::<SyncDataV1>();
            let offer = Offer::new(store.to_owned());
            cx.send(async move { sync.offer(Caller::default(), offer).await.map(drop) });
        }
    }

    fn synced(&mut self, asked: Asked, cx: &mut Cx<Act>) {
        let (store, ask) = match &asked {
            Asked::Changes(since) => (since.store.clone(), since.ask),
            Asked::Write(write) => (write.store.clone(), write.ask),
            _ => return,
        };
        if !synced::STORES.contains(&store.as_str()) {
            return;
        }
        let sync = cx.service::<SyncDataV1>();
        let loaded = lock(&self.book).loaded;
        let failed = (!loaded).then(|| "not-ready".to_owned());
        match asked {
            Asked::Changes(since) => {
                let pages = if loaded {
                    synced::pages(&lock(&self.book), ask, &store, since.since)
                } else {
                    vec![Page::default().with_ask(ask).with_store(store).with_failed(failed)]
                };
                cx.send(async move {
                    for page in pages {
                        sync.give(Caller::default(), page).await?;
                    }
                    Ok::<(), Failure>(())
                });
            }
            Asked::Write(write) => {
                if loaded {
                    synced::write(&mut lock(&self.book), &store, &write.entries);
                    self.settle(cx);
                }
                let written = Written::new(ask, store).with_mark(0).with_failed(failed);
                cx.send(async move { sync.wrote(Caller::default(), written).await.map(drop) });
            }
            _ => {},
        }
    }

    fn settle(&mut self, cx: &mut Cx<Act>) {
        let (changed, loaded) = {
            let book = lock(&self.book);
            let count = |number: usize| u32::try_from(number).unwrap_or(u32::MAX);
            (Changed::new().with_phrases(count(book.phrases.len())).with_bookmarks(count(book.links.len())), book.loaded)
        };
        if !loaded {
            return;
        }
        cx.run(store::flush(Arc::clone(&self.book), self.services(cx).db), Act::Flushed);
        for store in synced::STORES {
            let sync = cx.service::<SyncDataV1>();
            let offer = Offer::new(store.to_owned());
            cx.send(async move { sync.changed(Caller::default(), offer).await.map(drop) });
        }
        cx.publish(SnippetsV1::changed(), &changed);
        self.hand_over(cx);
    }

    fn hand_over(&mut self, cx: &mut Cx<Act>) {
        let lists = {
            let book = lock(&self.book);
            if !book.loaded {
                return;
            }
            find::lists(&book, cx)
        };
        cx.send(find::hand_over(cx.service::<SearchSourceV1>(), lists));
    }

    fn show(&mut self, target: String, cx: &mut Cx<Act>) {
        let shell = cx.service::<ShellIntegrationV1>();
        cx.run(async move { shell.open(Caller::default(), Open::new(target)).await }, Act::Shown);
    }

    fn ran(&mut self, run: Run, cx: &mut Cx<Act>) {
        let id = run.run;
        if run.is_for(find::ME, find::PHRASES) {
            let local = cx.local_ms() as i64;
            let work = crate::serve::copy(Arc::clone(&self.book), self.services(cx), run.item, local);
            cx.run(work, move |outcome| Act::Ran(id, outcome));
        } else if run.is_for(find::ME, find::LINKS) {
            let url = lock(&self.book).links.iter().find(|link| link.id == run.item).map(|link| link.url.clone());
            let shell = cx.service::<ShellIntegrationV1>();
            let work = async move {
                let target = url.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "the bookmark is gone"))?;
                shell.open(Caller::default(), Open::new(target)).await
            };
            cx.run(work, move |outcome| Act::Ran(id, outcome));
        }
    }

    fn clipped(&mut self, change: Change, cx: &mut Cx<Act>) {
        self.seen = self.seen.max(change.seq);
        let content = change.content;
        let held = [&content.text, &content.html, &content.image];
        for data in held.into_iter().flatten() {
            if let Data::Blob(id) = data {
                let (blob, id) = (cx.service::<BlobV1>(), *id);
                cx.send(async move { blob.release(Caller::default(), BlobId::new(id)).await.map(drop) });
            }
        }
        let fresh = now(cx).saturating_sub(change.at_ms) <= FRESH_MS;
        if change.private || change.written_by.is_some() || !fresh || !cx.setting::<bool>("notice") {
            return;
        }
        let Some(Data::Inline(text)) = content.text else {
            return;
        };
        let rules = Rules {
            web_only: cx.setting::<String>("matching") == "web",
            blocked: sites(&cx.setting::<Vec<String>>("blockedSites")),
            only: sites(&cx.setting::<Vec<String>>("onlySites")),
        };
        let Some(url) = offered(&text, &rules) else {
            return;
        };
        self.offer = Some(url);
        if lock(&self.book).loaded {
            self.offer_banner(cx);
        } else {
            self.screen.waiting = true;
        }
    }

    fn offer_banner(&mut self, cx: &mut Cx<Act>) {
        let Some(url) = &self.offer else {
            return;
        };
        let known = lock(&self.book).bookmarked(url);
        let buttons: Vec<Button> =
            if known { Vec::new() } else { vec![button(cx.t("offer.save")).primary().on(Act::Bookmark)] };
        let title = cx.t(if known { "offer.known" } else { "offer.title" }).to_owned();
        let banner = Banner::new()
            .with_title(title)
            .with_body(label(url))
            .with_icon(Some(fuyu_plugin::view::IconSource::Name("link".to_owned())))
            .with_buttons(buttons)
            .with_ttl_ms(BANNER_MS);
        cx.banner(BANNER, &banner);
    }

    fn bookmark_offer(&mut self, cx: &mut Cx<Act>) {
        let Some(url) = self.offer.take() else {
            return;
        };
        let at = now(cx);
        let added = lock(&self.book).bookmark(&url, "", at);
        let title = match added {
            Ok(_) => cx.t("offer.saved"),
            Err(Refused::Full) => cx.t("notice.fullLinks"),
            Err(_) => cx.t("offer.failed"),
        };
        let banner = Banner::new().with_title(title.to_owned()).with_body(label(&url)).with_ttl_ms(ANSWER_MS);
        cx.banner(BANNER, &banner);
        if added.is_ok() {
            self.settle(cx);
        }
    }
}

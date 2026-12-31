mod batch;
mod feed;
pub(super) mod restore;
#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, atomic::{AtomicBool, AtomicU64, Ordering}},
    time::Duration,
};

use app_kernel::Preferences;
use app_shell_settings::{TROUBLE, Target};
use app_shell_ui::board::welcome::{Action, Stage, Welcome};
use futures::{StreamExt, channel::mpsc::{UnboundedSender, unbounded}};
use fuyu_api::PluginRuntime;
use gpui::{AsyncApp, PathPromptOptions};
use serde::{Deserialize, Serialize};

use super::{Event, Front, Running};
use crate::{offer, old, places, words::Lang};
use batch::{Batch, Official};

const KEY: &str = "first_open";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const LIST: &str = include_str!("../../../packaging/first.json");
const CHECK_AGAIN: Duration = Duration::from_secs(30);

#[derive(Deserialize)]
struct List {
    publisher: String,
    defaults: BTreeMap<String, Vec<String>>,
    profiles: Vec<(String, String, Vec<String>)>,
    settings: BTreeMap<String, BTreeMap<String, bool>>,
    names: BTreeMap<String, [String; 2]>,
    changes: Vec<(String, String, String)>,
}

impl List {
    fn id(&self, name: &str) -> String {
        format!("{}{name}", self.publisher)
    }

    fn defaults(&self) -> BTreeSet<String> {
        self.defaults.values().flatten().map(|name| self.id(name)).collect()
    }

    fn label(&self, id: &str, lang: Lang) -> String {
        let name = id.strip_prefix(&self.publisher).unwrap_or(id);
        self.names.get(name).map_or_else(|| name.to_owned(), |pair| pair[usize::from(lang == Lang::En)].clone())
    }

    fn known(&self, id: &str) -> bool {
        id.strip_prefix(&self.publisher).is_some_and(|name| self.names.contains_key(name))
    }

    fn unread(&self, seen: &str, version: &str, lang: Lang) -> Vec<String> {
        self.changes.iter()
            .filter(|(at, _, _)| app_market::is_older(seen, at) && !app_market::is_older(version, at))
            .map(|(_, zh, en)| (if lang == Lang::Zh { zh } else { en }).clone())
            .collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    seen: Option<String>,
    pending: BTreeSet<String>,
    done: BTreeSet<String>,
    total: usize,
    #[serde(default)]
    defaults: bool,
    #[serde(default, skip_serializing_if = "restore::Decision::undecided")]
    restoration: restore::Decision,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    runtimes: BTreeMap<String, PluginRuntime>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    review: BTreeSet<String>,
}

impl Record {
    fn selectable(&self, id: &str) -> bool {
        !self.done.contains(id) && !self.review.contains(id)
    }

    fn begin(&mut self, chosen: BTreeSet<String>, defaults: bool) {
        self.defaults = defaults;
        self.seen = Some(VERSION.to_owned());
        self.pending = chosen.into_iter().filter(|id| self.selectable(id)).collect();
        self.total = self.pending.len();
        if !self.pending.is_empty() && self.restoration == restore::Decision::Confirmed {
            self.restoration = restore::Decision::WelcomeAfterRestore;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Idle,
    Hello,
    Tour(bool),
    Choose,
}

struct Guide {
    list: List,
    record: Record,
    page: Page,
    picked: BTreeSet<String>,
    details: bool,
    stage: Stage,
    lang: Lang,
    switch_revision: u64,
}

impl Guide {
    fn load(kept: &Preferences, returning: bool, lang: Lang) -> Result<Self, String> {
        let list: List = serde_json::from_str(LIST).map_err(|error| error.to_string())?;
        let mut record = kept.get::<Record>(KEY)?.unwrap_or_else(|| Record {
            seen: returning.then(|| VERSION.to_owned()),
            ..Record::default()
        });
        if !record.pending.iter().chain(&record.review).all(|id| list.known(id)) {
            return Err("unknown first-install item".into());
        }
        record.check_restoration()?;
        let hello = record.seen.is_none() && record.pending.is_empty() && record.review.is_empty();
        let page = if hello { Page::Hello } else { Page::Idle };
        Ok(Self {
            list, record, page, picked: BTreeSet::new(), details: false,
            stage: Stage::Installing, lang, switch_revision: 0,
        })
    }

    fn installed(&mut self, id: &str, mut adopt: impl FnMut(&str, bool)) {
        if self.record.defaults && self.record.pending.contains(id)
            && let Some(settings) = self.list.settings.get(id)
        {
            for (key, value) in settings {
                adopt(key, *value);
            }
        }
        self.record.pending.remove(id);
        self.record.runtimes.remove(id);
        self.record.review.remove(id);
        self.record.finish_welcome();
        if self.list.known(id) {
            self.record.done.insert(id.to_owned());
        }
        self.picked.remove(id);
        if self.record.seen.is_none() {
            self.act(Action::Empty);
        }
    }

    fn save(&mut self, kept: &Preferences, saved: &mut Option<Record>, decision: Option<Record>) -> Result<(), String> {
        let next = decision.as_ref().unwrap_or(&self.record);
        if saved.as_ref() != Some(next) {
            kept.set(KEY, next)?;
            *saved = Some(next.clone());
        }
        if let Some(record) = decision {
            if !record.pending.is_empty() && record.pending != self.record.pending {
                self.page = Page::Idle;
                self.stage = Stage::Installing;
                self.details = false;
            }
            self.record = record;
        }
        Ok(())
    }

    fn card(&self) -> Welcome {
        let lang = self.lang;
        if !self.record.pending.is_empty() {
            return Welcome::Pending {
                stage: self.stage,
                names: self.record.pending.iter().map(|id| self.list.label(id, lang)).collect(),
                total: self.record.total,
                details: self.details,
            };
        }
        match self.page {
            Page::Hello if places::EDITION_NEXT => Welcome::Fresh { tour: None },
            Page::Hello => Welcome::Hello,
            Page::Tour(expanded) if places::EDITION_NEXT => Welcome::Fresh { tour: Some(expanded) },
            Page::Tour(expanded) => Welcome::Tour { expanded },
            Page::Choose => Welcome::Choose {
                profiles: self.list.profiles.iter().map(|(zh, en, _)| (if lang == Lang::Zh { zh } else { en }).clone()).collect(),
                choices: self.list.names.iter().map(|(name, pair)| {
                    let id = self.list.id(name);
                    let allowed = self.record.selectable(&id);
                    (pair[usize::from(lang == Lang::En)].clone(), allowed.then(|| self.picked.contains(&id)))
                }).collect(),
            },
            Page::Idle => {
                let notes = self.record.seen.as_deref().map(|seen| self.list.unread(seen, VERSION, lang)).unwrap_or_default();
                if notes.is_empty() { Welcome::Idle } else { Welcome::Changes(notes) }
            }
        }
    }

    fn act(&mut self, action: Action) {
        if !self.record.pending.is_empty() || action == Action::Stop && !self.record.review.is_empty() {
            match action {
                Action::Stop => {
                    self.record.pending.clear();
                    self.record.runtimes.clear();
                    if self.record.restoration == restore::Decision::Confirmed {
                        self.record.review.clear();
                        self.record.restoration = restore::Decision::Skipped;
                    }
                    self.record.finish_welcome();
                }
                Action::Details => self.details = !self.details,
                Action::Guide => self.details = true,
                Action::Retry => self.stage = Stage::Installing,
                _ => {}
            }
            return;
        }
        match action {
            Action::Guide | Action::Back => self.page = Page::Hello,
            Action::Tour => self.page = Page::Tour(false),
            Action::Preview => {
                if let Page::Tour(open) = &mut self.page {
                    *open = !*open;
                }
            }
            Action::Choose => {
                self.picked.retain(|id| self.record.selectable(id));
                self.page = Page::Choose;
            }
            Action::Profile(index) => {
                if let Some((_, _, names)) = self.list.profiles.get(index) {
                    self.picked = names.iter().map(|name| self.list.id(name)).filter(|id| self.record.selectable(id)).collect();
                }
            }
            Action::Toggle(index) => {
                if let Some(name) = self.list.names.keys().nth(index) {
                    let id = self.list.id(name);
                    if self.record.selectable(&id) && !self.picked.remove(&id) {
                        self.picked.insert(id);
                    }
                }
            }
            Action::Skip | Action::Install if self.page != Page::Idle => {
                let chosen = if action == Action::Skip { self.list.defaults() } else { self.picked.clone() };
                if !chosen.is_empty() {
                    self.record.begin(chosen, action == Action::Skip);
                    self.page = Page::Idle;
                    self.stage = Stage::Installing;
                    self.details = false;
                }
            }
            Action::Empty | Action::Read | Action::Market => {
                self.page = Page::Idle;
                self.record.seen = Some(VERSION.to_owned());
            }
            _ => {}
        }
    }
}

enum Input {
    Plugins,
    Market,
    Switches,
    Restore(restore::Answer),
    Language(Lang),
    Action(Action),
    Installed(u64, String),
    Review(u64, String),
    Finished(u64, Result<(), Stage>),
    Retry(u64),
    Resumed,
}

pub(super) struct First {
    send: Arc<UnboundedSender<Input>>,
    restoration: Arc<tokio::sync::watch::Receiver<restore::Notice>>,
}

impl First {
    pub(super) fn start(
        kept: Preferences, engine: Running, returning: bool, safe: bool, mut lang: Lang,
        events: UnboundedSender<Event>, cx: &AsyncApp,
    ) -> Self {
        let (send, mut inbox) = unbounded();
        let send = Arc::new(send);
        let weak = Arc::downgrade(&send);
        let (publish, restoration) = restore::channel(weak.clone());
        let restoration = Arc::new(restoration);
        let shown = Arc::downgrade(&restoration);
        let changed = weak.clone();
        let switches = Arc::new(AtomicU64::new(0));
        let revision = switches.clone();
        kept.on_change(move |key| {
            if key == old::SWITCHES && let Some(next) = changed.upgrade() {
                revision.fetch_add(1, Ordering::Release);
                drop(next.unbounded_send(Input::Switches));
            }
        });
        let later = cx.background_executor().clone();
        cx.background_executor().spawn(async move {
            let mut guide = None;
            let mut batch = None::<Arc<AtomicBool>>;
            let mut turn = 0;
            let mut saved = None;
            let mut checked = None;
            let mut is_new = false;
            let mut last = Welcome::Starting;
            let show = |card| drop(events.unbounded_send(Event::Welcome(card)));
            while let Some(input) = inbox.next().await {
                if let Input::Language(new) = input {
                    lang = new;
                }
                let Some(engine) = engine.get() else { continue };
                if safe || engine.in_safe_mode() {
                    if let Some(stop) = batch.take() {
                        stop.store(true, Ordering::Release);
                        turn += 1;
                    }
                    if last != Welcome::Safe {
                        publish(restore::State::Safe);
                        last = Welcome::Safe;
                        show(last.clone());
                    }
                    continue;
                }
                let kernel = engine.kernel();
                if guide.is_none() {
                    let known = returning || !kernel.plugins().is_empty();
                    is_new = !known && matches!(kept.get::<serde_json::Value>(KEY), Ok(None));
                    match Guide::load(&kept, known, lang) {
                        Ok(loaded) => guide = Some(loaded),
                        Err(error) => {
                            log::error!("first install: {error}");
                            publish(restore::State::Storage);
                            last = Welcome::Storage;
                            show(Welcome::Storage);
                            continue;
                        }
                    }
                }
                let Some(guide) = guide.as_mut() else { continue };
                guide.lang = lang;
                guide.switch_revision = switches.load(Ordering::Acquire);
                let found = |guide: &mut Guide, id: &str| {
                    guide.installed(id, |key, value| {
                        if let Err(error) = kernel.adopt(id, key, value.into()) {
                            log::warn!("first install: {id} {key}: {error}");
                        }
                    });
                };
                let plugins_changed = matches!(input, Input::Plugins);
                let mut decision = None;
                match input {
                    Input::Restore(answer) => {
                        let Some(feed) = shown.upgrade() else { break };
                        let notice = feed.borrow().clone();
                        if !matches!(notice.state, restore::State::Ready(_) | restore::State::WaitingForMarket) {
                            continue;
                        }
                        let fresh = guide.restoration(&kept, engine, batch.is_some());
                        decision = notice.answer(&guide.record, &fresh, answer, switches.load(Ordering::Acquire));
                        if decision.is_none() {
                            publish(fresh);
                            continue;
                        }
                    }
                    Input::Action(action) => {
                        if action == Action::Stop || guide.record.pending.is_empty() && batch.is_some() {
                            if let Some(stop) = batch.take() {
                                stop.store(true, Ordering::Release);
                            }
                            turn += 1;
                        }
                        guide.act(action);
                    }
                    Input::Review(token, id) if token == turn && batch.is_some() => {
                        guide.record.pause(id);
                    }
                    Input::Installed(token, id) if token == turn && batch.is_some() => {
                        if kernel.plugins().iter().any(|plugin| *plugin.id == *id) {
                            found(guide, &id);
                        } else {
                            guide.installed(&id, |_, _| {});
                        }
                    }
                    Input::Finished(token, result) if token == turn => {
                        batch = None;
                        checked = engine.stall().and_then(|stall| {
                            let shelf = stall.market.shelf();
                            guide.record.pause_changed(&shelf);
                            shelf.checked
                        });
                        if let Err(stage) = result {
                            guide.stage = stage;
                        }
                        if guide.stage == Stage::Offline && !guide.record.pending.is_empty() && let Some(next) = weak.upgrade() {
                            let retry = later.clone();
                            later.spawn(async move {
                                retry.timer(CHECK_AGAIN).await;
                                drop(next.unbounded_send(Input::Retry(token)));
                            }).detach();
                        }
                    }
                    Input::Retry(token) if token == turn => guide.act(Action::Retry),
                    Input::Resumed if guide.stage == Stage::Offline => guide.act(Action::Retry),
                    Input::Market if !guide.record.pending.is_empty() && batch.is_none() => {
                        let refreshed = engine.stall().is_some_and(|stall| {
                            let shelf = stall.market.shelf();
                            guide.record.pause_changed(&shelf);
                            !shelf.is_checking && shelf.trouble.is_none() && shelf.checked != checked
                        });
                        if refreshed && matches!(guide.stage, Stage::Offline | Stage::Missing) {
                            guide.act(Action::Retry);
                        } else if guide.record.review.is_empty() {
                            continue;
                        }
                    }
                    Input::Market | Input::Resumed | Input::Switches
                        if !guide.record.pending.is_empty() && (batch.is_some() || guide.record.review.is_empty()) => continue,
                    Input::Language(_) | Input::Plugins | Input::Market | Input::Resumed | Input::Switches => {}
                    _ => continue,
                }
                if decision.is_none() && (plugins_changed || !guide.record.pending.is_empty() || !guide.record.review.is_empty()) {
                    for plugin in kernel.plugins() {
                        found(guide, &plugin.id);
                    }
                    if (!guide.record.review.is_empty() || !guide.record.runtimes.is_empty())
                        && let Some(stall) = engine.stall()
                    {
                        guide.retire_removed(|id| stall.market.was_installed(id));
                    }
                }
                if let Err(error) = guide.save(&kept, &mut saved, decision) {
                    log::error!("first install: {error}");
                    if let Some(stop) = &batch {
                        stop.store(true, Ordering::Release);
                    }
                    last = Welcome::Storage;
                    publish(restore::State::Storage);
                    show(last.clone());
                    continue;
                }
                if std::mem::take(&mut is_new)
                    && let Err(error) = app_shell_settings::wear_preset(&kept, app_shell_settings::FIRST_PRESET)
                {
                    log::warn!("first install: the alert preset was not kept: {error}");
                }
                if !guide.record.pending.is_empty() && batch.is_none() && guide.stage == Stage::Installing {
                    if let Some(stall) = engine.stall() {
                        turn += 1;
                        let token = turn;
                        let Some(report) = weak.upgrade() else { break };
                        let stop = Arc::new(AtomicBool::new(false));
                        batch = Some(Arc::clone(&stop));
                        let ids = guide.record.pending.iter().cloned().collect();
                        let runtimes = (guide.record.restoration == restore::Decision::Confirmed)
                            .then(|| guide.record.runtimes.clone());
                        let official = Official { market: stall.market };
                        let work = stall.runtime.spawn(async move {
                            let done = |id| drop(report.unbounded_send(Input::Installed(token, id)));
                            if let Some(runtimes) = runtimes {
                                let review = |id| drop(report.unbounded_send(Input::Review(token, id)));
                                official.run(ids, Some(&runtimes), stop, done, review).await
                            } else {
                                official.install(ids, stop, done).await
                            }
                        });
                        let next = weak.clone();
                        later.spawn(async move {
                            let result = work.await.unwrap_or(Err(Stage::Failed));
                            if let Some(next) = next.upgrade() {
                                drop(next.unbounded_send(Input::Finished(token, result)));
                            }
                        }).detach();
                    } else {
                        guide.stage = Stage::Unavailable;
                    }
                }
                publish(guide.restoration(&kept, engine, batch.is_some()));
                let card = guide.card();
                if last != card {
                    last = card.clone();
                    show(card);
                }
            }
        }).detach();
        Self { send, restoration }
    }

    pub(super) fn resumed(&self) {
        drop(self.send.unbounded_send(Input::Resumed));
    }

    pub(super) fn plugins(&self) {
        drop(self.send.unbounded_send(Input::Plugins));
    }

    pub(super) fn market(&self) {
        use restore::State;
        if matches!(self.restoration.borrow().state, State::Missing | State::Damaged | State::Skipped | State::Safe) {
            return;
        }
        drop(self.send.unbounded_send(Input::Market));
    }

    pub(super) fn language(&self, lang: Lang) {
        drop(self.send.unbounded_send(Input::Language(lang)));
    }
}

impl Front {
    pub(super) fn guide(&self, action: Action, cx: &mut AsyncApp) {
        if action == Action::Guide {
            self.step(app_shell_core::tray::IslandStep::Show { focused: false }, cx);
            drop(self.island().update(cx, |island, window, cx| self.plugins.open_home(island, window, cx)));
        }
        match action {
            Action::Trouble => cx.update(|cx| self.settings.show(Target::Page(TROUBLE), cx)),
            Action::Plugins => cx.update(|cx| self.settings.show(Target::Page("plugins"), cx)),
            Action::Market => {
                let ready = self.engine.get().and_then(|engine| engine.stall()).is_some();
                cx.update(|cx| self.settings.show(Target::Page(if ready { "market" } else { TROUBLE }), cx));
                if !ready {
                    return;
                }
            }
            Action::File => {
                let prompt = cx.update(|cx| cx.prompt_for_paths(PathPromptOptions {
                    files: true, directories: false, multiple: true, prompt: None,
                }));
                let (events, lang, engine) = (self.events.clone(), self.lang.get(), Arc::clone(&self.engine));
                cx.spawn(async move |_| {
                    if let Ok(Ok(Some(files))) = prompt.await {
                        let files = files.into_iter().map(|file| file.to_string_lossy().into_owned()).collect();
                        offer::look(files, lang, engine, events);
                    }
                }).detach();
                return;
            }
            _ => {}
        }
        drop(self.first.send.unbounded_send(Input::Action(action)));
    }
}

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_contracts_plugins::commands::Plugin;
use fuyu_contracts_search::source::{
    Action, Change, Found, Held, Item, Items, MAX_ACTIONS, MAX_FOUND, MAX_ITEMS, MAX_SOURCES, MAX_WAIT_MS, MAX_WORDS,
    Ran, STALE, Source, WAIT_MS, Who,
};
use fuyu_plugin::Failure;
use fuyu_system_data::db::Statement;
use fuyu_system_data::text::Spelling;

use crate::matching::{Word, is_han};
use crate::mine::{Fallbacks, Pins, Place, Uses};
use crate::{PLUGIN_ID, own, store};

const MIN_WAIT_MS: u32 = 50;
const LONGEST_ID: usize = 200;
const LONGEST_PATH: usize = 1_000;

pub type Shared = Arc<Mutex<Book>>;

pub fn lock(book: &Shared) -> MutexGuard<'_, Book> {
    book.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub item: Item,
    pub at: i64,
    pub title: Word,
    pub words: Vec<Word>,
    pub letters: u64,
}

fn texts(item: &Item) -> impl Iterator<Item = &String> {
    [&item.title].into_iter().chain(&item.words)
}

impl Entry {
    pub fn new(item: Item, at: i64, spellings: &[Spelling]) -> Self {
        let nothing = Spelling::default();
        let mut words: Vec<Word> =
            texts(&item).enumerate().map(|(at, text)| Word::new(text, spellings.get(at).unwrap_or(&nothing))).collect();
        let letters = words.iter().fold(0, |all, word| all | word.letters());
        let title = words.remove(0);
        Self { item, at, title, words, letters }
    }

    pub fn spelled(&self) -> impl Iterator<Item = (&str, &Word)> {
        texts(&self.item).map(String::as_str).zip([&self.title].into_iter().chain(&self.words))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Kept {
    pub number: i64,
    pub who: Who,
    pub source: Source,
    pub mark: String,
    pub entries: Vec<Entry>,
    pub problem: Option<String>,
    seen: u64,
    turn: u64,
}

impl Kept {
    pub fn known(number: i64, who: Who, source: Source, mark: String) -> Self {
        Self { number, who, source, mark, ..Self::default() }
    }

    pub fn held(&self) -> Held {
        Held::new().with_mark(self.mark.clone()).with_count(u32::try_from(self.entries.len()).unwrap_or(u32::MAX))
    }
}

#[derive(Debug, Default)]
pub struct Question {
    pub text: String,
    pub asked: bool,
    pub late: bool,
    pub pending: Vec<(Who, u32)>,
    pub found: Vec<(Who, Vec<Found>)>,
}

impl Question {
    pub fn is_open(&self) -> bool {
        !self.asked || !self.pending.is_empty()
    }
}

#[derive(Default)]
pub struct Book {
    pub loaded: bool,
    pub sources: Vec<Kept>,
    pub uses: Uses,
    pub pins: Pins,
    pub fallbacks: Fallbacks,
    pub questions: BTreeMap<u64, Question>,
    pub runs: BTreeMap<u64, (Who, Option<Ran>)>,
    pub db: Option<u64>,
    pub writing: bool,
    pub writes: VecDeque<Vec<Statement>>,
    plugins: Option<BTreeMap<String, bool>>,
    last: u64,
}

pub struct Order {
    who: Who,
    turn: u64,
    items: Vec<Item>,
    gone: Vec<String>,
    was: Option<String>,
    mark: String,
    known: HashMap<String, Spelling>,
    pub unknown: Vec<String>,
}

fn cut(text: &str, most: usize) -> String {
    let text = text.trim();
    text.char_indices().nth(most).map_or(text, |(at, _)| &text[..at]).to_owned()
}

fn clean_actions(actions: Vec<Action>) -> Vec<Action> {
    let whole = actions.into_iter().filter(|action| !action.id.is_empty() && !action.title.trim().is_empty());
    whole.take(MAX_ACTIONS).collect()
}

fn clean(item: Item, longest_id: usize) -> Option<Item> {
    let title = cut(&item.title, 200);
    if item.id.is_empty() || item.id.chars().count() > longest_id || title.is_empty() {
        return None;
    }
    let words = item.words.iter().map(|word| cut(word, 64)).filter(|word| !word.is_empty());
    Some(Item::new(item.id, title)
        .with_subtitle(cut(&item.subtitle, 300))
        .with_icon(cut(&item.icon, 64))
        .with_words(words.take(MAX_WORDS).collect())
        .with_keyword(cut(&item.keyword, 16).to_lowercase())
        .with_same_as(item.same_as)
        .with_actions(clean_actions(item.actions)))
}

fn clean_all(items: Vec<Item>, longest_id: usize) -> Vec<Item> {
    let mut seen = HashSet::new();
    items.into_iter().filter_map(|item| clean(item, longest_id)).filter(|item| seen.insert(item.id.clone())).take(MAX_ITEMS).collect()
}

fn clean_source(source: Source) -> Result<Source, Failure> {
    let plain = |one: char| one.is_ascii_lowercase() || one.is_ascii_digit();
    let id_ok = (1..=63).contains(&source.id.len()) && source.id.chars().all(|one| plain(one) || ".-_".contains(one));
    let keyword_ok = source.keyword.len() <= 12 && source.keyword.chars().all(plain);
    if !id_ok || !keyword_ok {
        return Err(Failure::new(Failure::BAD_PARAMS, "the id or the keyword of the source is not allowed"));
    }
    let title = Some(cut(&source.title, 40)).filter(|title| !title.is_empty());
    let mut source = source;
    source.title = title.unwrap_or_else(|| source.id.clone());
    source.order = source.order.clamp(-1000, 1000);
    source.actions = clean_actions(source.actions);
    Ok(source)
}

fn unregistered() -> Failure {
    Failure::new(Failure::NOT_FOUND, "register the source first")
}

fn stale() -> Failure {
    Failure::new(STALE, "put the whole list")
}

impl Book {
    pub fn number(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    pub fn find(&self, who: &Who) -> Option<&Kept> {
        self.sources.iter().find(|kept| kept.who == *who)
    }

    fn find_mut(&mut self, who: &Who) -> Option<&mut Kept> {
        self.sources.iter_mut().find(|kept| kept.who == *who)
    }

    pub fn is_on(&self, plugin: &str) -> bool {
        let known = self.plugins.as_ref().map(|plugins| plugins.get(plugin) == Some(&true));
        plugin == PLUGIN_ID || known.unwrap_or(true)
    }

    pub fn live(&self) -> impl Iterator<Item = &Kept> {
        self.sources.iter().filter(|kept| self.is_on(&kept.who.plugin))
    }

    pub fn chosen_apps(&self) -> Option<HashSet<&str>> {
        let (plugin, source) = own::CHOSEN_APPS;
        let chosen = self.live().find(|kept| kept.who.plugin == plugin && kept.who.source == source)?;
        let paths: HashSet<&str> = chosen.entries.iter().map(|entry| entry.item.same_as.as_str()).collect();
        (!paths.is_empty()).then_some(paths)
    }

    pub fn has_keyword(&self, kept: &Kept) -> bool {
        let word = &kept.source.keyword;
        let first = self.live().find(|other| other.source.keyword == *word);
        !word.is_empty() && first.is_some_and(|first| first.who == kept.who)
    }

    pub fn item(&self, place: &Place) -> Option<&Item> {
        let entries = &self.find(&place.who)?.entries;
        entries.iter().find(|entry| entry.item.id == place.id).map(|entry| &entry.item)
    }

    pub fn register(&mut self, plugin: &str, source: Source) -> Result<Held, Failure> {
        let source = clean_source(source)?;
        let who = Who::new(plugin, &source.id);
        let seen = self.number();
        if let Some(kept) = self.find_mut(&who) {
            kept.seen = seen;
            let held = kept.held();
            if kept.source != source {
                kept.source = source;
                let write = store::source(kept);
                self.writes.push_back(vec![write]);
            }
            return Ok(held);
        }
        if self.sources.iter().filter(|kept| kept.who.plugin == plugin).count() >= MAX_SOURCES {
            return Err(Failure::new(Failure::BAD_PARAMS, format!("{MAX_SOURCES} sources at most")));
        }
        let number = self.sources.iter().map(|kept| kept.number + 1).max().unwrap_or(1);
        let kept = Kept { number, who, source, seen, ..Kept::default() };
        self.writes.push_back(vec![store::source(&kept)]);
        self.sources.push(kept);
        Ok(Held::default())
    }

    pub fn remove(&mut self, who: &Who) -> bool {
        let Some(at) = self.sources.iter().position(|kept| kept.who == *who) else {
            return false;
        };
        let kept = self.sources.remove(at);
        self.writes.push_back(store::remove(kept.number));
        self.drop_answers(who);
        true
    }

    pub fn distrust(&mut self) {
        self.sources.iter_mut().for_each(|kept| kept.mark.clear());
        self.writes.push_back(store::distrust());
    }

    fn drop_answers(&mut self, who: &Who) {
        for question in self.questions.values_mut() {
            question.pending.retain(|(waits, _)| waits != who);
            question.found.retain(|(from, _)| from != who);
        }
    }

    pub fn set_plugins(&mut self, plugins: Vec<Plugin>, asked_at: u64) {
        if plugins.is_empty() {
            self.plugins = None;
            return;
        }
        let on: BTreeMap<String, bool> = plugins.into_iter().map(|plugin| (plugin.id, plugin.on)).collect();
        let left = self.sources.iter().filter(|kept| kept.who.plugin != PLUGIN_ID && kept.seen < asked_at);
        let left: Vec<Who> = left.filter(|kept| !on.contains_key(&kept.who.plugin)).map(|kept| kept.who.clone()).collect();
        for who in &left {
            self.remove(who);
        }
        self.plugins = Some(on);
        let off = self.sources.iter().filter(|kept| !self.is_on(&kept.who.plugin));
        for who in off.map(|kept| kept.who.clone()).collect::<Vec<_>>() {
            self.drop_answers(&who);
        }
    }

    fn order(&mut self, who: Who, change: Change, whole: bool) -> Result<Order, Failure> {
        let turn = self.number();
        let kept = self.find(&who).ok_or_else(unregistered)?;
        let was = (!whole).then_some(change.was);
        if was.as_ref().is_some_and(|was| *was != kept.mark) {
            return Err(stale());
        }
        let longest_id = if who.plugin == PLUGIN_ID { LONGEST_PATH } else { LONGEST_ID };
        let items = clean_all(change.put, longest_id);
        let old = kept.entries.iter().flat_map(Entry::spelled).filter(|(_, word)| word.is_spelled());
        let old: HashMap<&str, &Word> = old.collect();
        let (mut known, mut unknown, mut seen) = (HashMap::new(), Vec::new(), HashSet::new());
        for text in items.iter().flat_map(texts).filter(|text| is_han(text) && seen.insert(text.as_str())) {
            match old.get(text.as_str()) {
                Some(word) => drop(known.insert(text.clone(), word.spelling())),
                None => unknown.push(text.clone()),
            }
        }
        Ok(Order { who, turn, items, gone: change.gone, was, mark: change.mark, known, unknown })
    }

    pub fn order_put(&mut self, plugin: &str, request: Items) -> Result<Order, Failure> {
        let who = Who::new(plugin, request.source);
        self.order(who, Change::default().with_put(request.items).with_mark(request.mark), true)
    }

    pub fn order_change(&mut self, plugin: &str, request: Change) -> Result<Order, Failure> {
        self.order(Who::new(plugin, &request.source), request, false)
    }

    pub fn is_same(&self, order: &Order) -> bool {
        let entries = self.find(&order.who).map(|kept| kept.entries.iter().map(|entry| &entry.item));
        order.unknown.is_empty() && entries.is_some_and(|items| items.eq(&order.items))
    }

    pub fn fill(&mut self, order: Order, spelled: Option<Vec<Spelling>>) -> Result<Held, Failure> {
        let kept = self.find_mut(&order.who).ok_or_else(unregistered)?;
        if order.was.as_ref().is_some_and(|was| *was != kept.mark) {
            return Err(stale());
        }
        if kept.turn > order.turn {
            return Ok(kept.held());
        }
        kept.turn = order.turn;
        let complete = spelled.is_some() || order.unknown.is_empty();
        let mut known = order.known;
        known.extend(order.unknown.into_iter().zip(spelled.unwrap_or_default()));
        let make = |item: Item, at: i64| {
            let spelled: Vec<Spelling> = texts(&item).map(|text| known.get(text).cloned().unwrap_or_default()).collect();
            Entry::new(item, at, &spelled)
        };
        kept.mark = if complete { order.mark } else { String::new() };
        let writes = if order.was.is_none() {
            kept.entries = order.items.into_iter().zip(0..).map(|(item, at)| make(item, at)).collect();
            store::whole(kept)
        } else {
            let gone: HashSet<&String> = order.gone.iter().collect();
            kept.entries.retain(|entry| !gone.contains(&entry.item.id));
            let places = kept.entries.iter().enumerate().map(|(place, entry)| (entry.item.id.clone(), place));
            let places: HashMap<String, usize> = places.collect();
            let mut next = kept.entries.iter().map(|entry| entry.at + 1).max().unwrap_or(0);
            let mut touched = Vec::new();
            for item in order.items {
                if let Some(place) = places.get(&item.id) {
                    kept.entries[*place] = make(item, kept.entries[*place].at);
                    touched.push(*place);
                } else if kept.entries.len() < MAX_ITEMS {
                    touched.push(kept.entries.len());
                    kept.entries.push(make(item, next));
                    next += 1;
                }
            }
            store::part(kept, &order.gone, &touched)
        };
        let held = kept.held();
        self.writes.extend(writes);
        Ok(held)
    }

    pub fn begin(&mut self, text: &str, only: Option<&Who>) -> Option<u64> {
        let long = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
        let pending = self.live().filter(|kept| only.is_none_or(|only| *only == kept.who)).filter_map(|kept| {
            let asks = kept.source.asks.filter(|asks| long >= asks.min_chars.min(50))?;
            let wait = if asks.wait_ms == 0 { WAIT_MS } else { asks.wait_ms.clamp(MIN_WAIT_MS, MAX_WAIT_MS) };
            Some((kept.who.clone(), wait))
        });
        let pending: Vec<(Who, u32)> = pending.collect();
        if text.is_empty() || pending.is_empty() {
            return None;
        }
        let number = self.number();
        self.questions.insert(number, Question { text: text.to_owned(), pending, ..Question::default() });
        Some(number)
    }

    pub fn answer(&mut self, number: u64, who: &Who, items: Vec<Found>, problem: Option<String>) -> bool {
        let Some(question) = self.questions.get_mut(&number) else { return false };
        let Some(at) = question.pending.iter().position(|(waits, _)| waits == who) else { return false };
        question.pending.remove(at);
        let mut seen = HashSet::new();
        let found = items.into_iter().filter_map(|found| Some(Found::new(clean(found.item, LONGEST_ID)?, found.score)));
        let found = found.filter(|found| seen.insert(found.item.id.clone())).take(MAX_FOUND).collect();
        question.found.push((who.clone(), found));
        self.say(who, problem);
        true
    }

    pub fn late(&mut self, number: u64, wait_ms: u32) {
        let Some(question) = self.questions.get_mut(&number) else { return };
        let (late, left): (Vec<_>, Vec<_>) =
            std::mem::take(&mut question.pending).into_iter().partition(|(_, wait)| *wait == wait_ms);
        question.pending = left;
        question.late |= !late.is_empty();
        for (who, _) in late {
            self.say(&who, Some(Failure::TIMEOUT.to_owned()));
        }
    }

    fn say(&mut self, who: &Who, problem: Option<String>) {
        if let Some(kept) = self.find_mut(who) {
            kept.problem = problem.map(|problem| cut(&problem, 200));
        }
    }
}

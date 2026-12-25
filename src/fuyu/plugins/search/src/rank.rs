use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, HashMap, HashSet};

use fuyu_contracts_search::source::{Found, Item, MAX_FOUND, Who};

use crate::book::{Book, Entry, Kept};
use crate::matching::{Wanted, score};
use crate::mine::{Place, Use};
use crate::own;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Input {
    pub text: String,
    pub only: Option<Who>,
    pub keyword: Option<String>,
}

impl Input {
    pub fn is_blank(&self) -> bool {
        self.text.is_empty() && !self.is_scoped()
    }

    pub fn is_scoped(&self) -> bool {
        self.only.is_some() || self.keyword.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub place: Place,
    pub item: Item,
}

pub fn read(book: &Book, raw: &str) -> Input {
    let raw = raw.trim();
    if let Some((first, rest)) = raw.split_once(char::is_whitespace) {
        let first = first.to_lowercase();
        let text = rest.trim().to_owned();
        if let Some(kept) = book.live().find(|kept| kept.source.keyword == first) {
            return Input { text, only: Some(kept.who.clone()), keyword: None };
        }
        if book.live().flat_map(|kept| &kept.entries).any(|entry| entry.item.keyword == first) {
            return Input { text, only: None, keyword: Some(first) };
        }
    }
    Input { text: raw.to_owned(), ..Input::default() }
}

struct Candidate<'a> {
    kept: &'a Kept,
    item: &'a Item,
    rank: f64,
}

fn compare(a: &Candidate<'_>, b: &Candidate<'_>) -> Ordering {
    let long = |one: &Candidate<'_>| one.item.title.chars().count();
    b.rank
        .total_cmp(&a.rank)
        .then_with(|| a.kept.source.order.cmp(&b.kept.source.order))
        .then_with(|| long(a).cmp(&long(b)))
        .then_with(|| a.item.title.to_lowercase().cmp(&b.item.title.to_lowercase()))
        .then_with(|| a.kept.number.cmp(&b.kept.number))
}

fn boost(used: Option<&BTreeMap<String, Use>>, id: &str, now: i64) -> f64 {
    used.and_then(|used| used.get(id)).map_or(0.0, |used| used.boost(now))
}

fn drop_same(all: &mut Vec<Candidate<'_>>) {
    let mut best: HashMap<&str, usize> = HashMap::new();
    for (at, one) in all.iter().enumerate().filter(|(_, one)| !one.item.same_as.is_empty()) {
        let known = best.entry(&one.item.same_as).or_insert(at);
        let (old, order) = (&all[*known], one.kept.source.order);
        if old.rank < one.rank || old.rank == one.rank && order < old.kept.source.order {
            *known = at;
        }
    }
    if !best.is_empty() {
        let mut at = 0;
        all.retain(|one| {
            let stays = one.item.same_as.is_empty() || best.get(one.item.same_as.as_str()) == Some(&at);
            at += 1;
            stays
        });
    }
}

fn shows(chosen: Option<&HashSet<&str>>, kept: &Kept, entry: &Entry) -> bool {
    !own::is_apps(&kept.who) || chosen.is_none_or(|chosen| chosen.contains(entry.item.same_as.as_str()))
}

fn recent(book: &Book, limit: usize) -> Vec<Shown> {
    let chosen = book.chosen_apps();
    let mut used: Vec<(i64, &Kept, &Entry)> = Vec::new();
    for kept in book.live() {
        let Some(uses) = book.uses.of(&kept.who) else { continue };
        let entries = kept.entries.iter().filter(|entry| shows(chosen.as_ref(), kept, entry));
        used.extend(entries.filter_map(|entry| Some((uses.get(&entry.item.id)?.at, kept, entry))));
    }
    used.sort_by_key(|(at, _, _)| Reverse(*at));
    let shown = used.into_iter().take(limit);
    shown.map(|(_, kept, entry)| Shown { place: Place::new(&kept.who, &entry.item.id), item: entry.item.clone() }).collect()
}

pub fn rank(book: &Book, input: &Input, found: &[(Who, Vec<Found>)], now: i64, limit: usize) -> Vec<Shown> {
    if input.is_blank() {
        return recent(book, limit);
    }
    let wanted = Wanted::new(&input.text);
    let chosen = book.chosen_apps();
    let mut all: Vec<Candidate<'_>> = Vec::new();
    for kept in book.live().filter(|kept| input.only.as_ref().is_none_or(|only| *only == kept.who)) {
        let used = book.uses.of(&kept.who);
        for entry in kept.entries.iter().filter(|entry| shows(chosen.as_ref(), kept, entry)) {
            let rank = match &input.keyword {
                Some(keyword) if entry.item.keyword == *keyword => 1_000.0,
                Some(_) => continue,
                None if wanted.is_empty() => 50.0 + boost(used, &entry.item.id, now),
                None if !wanted.may_be_in(entry.letters) => continue,
                None => match score(&wanted, &entry.title, &entry.words) {
                    score if score > 0.0 => score * 100.0 + boost(used, &entry.item.id, now),
                    _ => continue,
                },
            };
            all.push(Candidate { kept, item: &entry.item, rank });
        }
        let answers = found.iter().filter(|(who, _)| input.keyword.is_none() && *who == kept.who);
        for one in answers.flat_map(|(_, items)| items) {
            let score = if one.score.is_finite() { f64::from(one.score.clamp(0.0, 1.0)) } else { 0.5 };
            all.push(Candidate { kept, item: &one.item, rank: score * 100.0 + boost(used, &one.item.id, now) });
        }
    }
    drop_same(&mut all);
    let few = limit + MAX_FOUND;
    if all.len() > few {
        all.select_nth_unstable_by(few, compare);
        all.truncate(few);
    }
    all.sort_by(compare);
    let mut shown: Vec<Shown> = Vec::new();
    for one in all {
        let place = Place::new(&one.kept.who, &one.item.id);
        if shown.len() < limit && !shown.iter().any(|known| known.place == place) {
            shown.push(Shown { place, item: one.item.clone() });
        }
    }
    shown
}

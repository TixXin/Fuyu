pub mod civil;
mod manage;
pub mod model;
pub mod nmc;
mod old;
pub mod open_meteo;
mod page;
pub mod places;
mod say;
pub mod services;
pub mod shelf;
pub mod sources;
pub mod web;
mod widget;
pub mod world;
mod zone;

use std::sync::{Arc, Mutex};

use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::view::{Action, Banner, IconSource, Level, Tone, Trail};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::timer::{After, Cancel, Due, Every, Now};
use serde::{Deserialize, Serialize};

use crate::model::{
    City, EXTREME_QUIET_MS, Entry, MAX_CITIES, Problem, RAIN_QUIET_MS, RAINING_QUIET_MS, Rain, SourceFailure, extreme_of, icon_of,
    is_quiet, keep_unique, rain_of, sample_city,
};
use crate::old::Outcome;
use crate::say::Prefs;
use crate::services::{FsV1, IslandOpen, IslandSettings, IslandV1, LegacyV1, NetV1, TimerV1};
use crate::shelf::Shelf;
use crate::sources::Found;
use crate::web::{Stations, Web};

pub const PAGE: &str = "main";
pub const BAR: &str = "bar";
pub const WIDGET: &str = "card";
pub const CITIES: &str = "cities";
pub const BANNER_RAIN: &str = "rain";
pub const BANNER_EXTREME: &str = "extreme";
pub const SEARCH_INPUT: &str = "search";

const REFRESH: &str = "refresh";
const RETRY: &str = "retry";
const OLD: &str = "old";
const RETRY_MINUTES: [u64; 5] = [1, 2, 5, 10, 10];
const AIR_AGAIN_MS: i64 = 10 * 60_000;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Weather {
    pub imported: bool,
    pub touched: bool,
    pub cities: Vec<City>,
    pub active: String,
    pub sample: bool,
    pub entries: Shelf<Entry>,

    #[serde(skip)]
    pub problems: Shelf<Problem>,
    #[serde(skip)]
    pub unreadable: bool,
    #[serde(skip)]
    pub managing: bool,
    #[serde(skip)]
    pub search: Search,
    #[serde(skip)]
    flying: Shelf<u64>,
    #[serde(skip)]
    turn: u64,
    #[serde(skip)]
    stations: Arc<Mutex<Stations>>,
    #[serde(skip)]
    last: Prefs,
    #[serde(skip)]
    every: u64,
    #[serde(skip)]
    failures: usize,
    #[serde(skip)]
    retrying: bool,
    #[serde(skip)]
    old_tries: u32,
    #[serde(skip)]
    on_bar: bool,
    #[serde(skip)]
    offset_min: Option<i32>,
}

#[derive(Default)]
pub struct Search {
    pub text: String,
    pub turn: u64,
    pub is_busy: bool,
    pub is_locating: bool,
    pub could_not_locate: bool,
    pub found: Option<Vec<City>>,
    pub problem: Option<Vec<SourceFailure>>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Refresh,
    Pick,
    OpenPage,
    OpenSettings,
    CloseManage,
    Sample,
    Type,
    Search,
    Locate,
    Add(Box<City>),
    Remove(String),
    Lead(String),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Clock(Now),
    #[serde(skip)]
    Fetched(String, u64, Box<Result<Found, Problem>>),
    #[serde(skip)]
    Searched(u64, Result<Vec<City>, Vec<SourceFailure>>),
    #[serde(skip)]
    Located(Box<Result<City, Failure>>),
    #[serde(skip)]
    Imported(Result<Outcome, Failure>),
    #[serde(skip)]
    SettingsOpened(bool),
}

impl Weather {
    pub fn primary(&self) -> Option<&City> {
        self.cities.first()
    }

    pub fn active_city(&self) -> Option<&City> {
        self.cities.iter().find(|city| city.id == self.active).or(self.cities.first())
    }

    pub fn is_loading(&self, id: &str) -> bool {
        self.flying.has(id)
    }

    pub fn is_waiting(&self) -> bool {
        !self.imported && !self.unreadable
    }

    pub fn local(&self, at_ms: i64, env: &Env) -> i64 {
        let by_env = env.local_ms() as i64 - env.now_ms() as i64;
        at_ms + self.offset_min.map_or(by_env, |minutes| i64::from(minutes) * 60_000)
    }

    fn web(&self, cx: &Cx<Act>) -> Web {
        Web { net: cx.service::<NetV1>(), timer: cx.service::<TimerV1>(), stations: Arc::clone(&self.stations) }
    }

    fn is_fresh(&self, id: &str, prefs: &Prefs, now: i64) -> bool {
        let Some(entry) = self.entries.get(id) else { return false };
        let needs_air = prefs.air && entry.aqi.is_none() && entry.aqi_at.is_none_or(|at| now - at > AIR_AGAIN_MS);
        let lasts = (prefs.interval() as i64 - 1) * 60_000;
        !needs_air && (0..lasts).contains(&(now - entry.fetched_at))
    }

    fn fetch(&mut self, id: &str, replaces: bool, cx: &mut Cx<Act>) {
        let Some(city) = self.cities.iter().find(|city| city.id == id).cloned() else { return };
        if self.flying.has(id) && !replaces {
            return;
        }
        self.turn += 1;
        let (id, turn) = (id.to_owned(), self.turn);
        self.flying.put(&id, turn);
        let ask = Prefs::read(cx).ask(cx.now_ms() as i64);
        cx.run(sources::fetch(self.web(cx), city, ask), move |result| Act::Fetched(id, turn, Box::new(result)));
    }

    fn fetch_stale(&mut self, id: &str, cx: &mut Cx<Act>) {
        let (prefs, now) = (Prefs::read(cx), cx.now_ms() as i64);
        if !matches!(self.problems.get(id), Some(Problem::NoPlace(_))) && (self.problems.has(id) || !self.is_fresh(id, &prefs, now)) {
            self.fetch(id, false, cx);
        }
    }

    fn shown(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.primary().into_iter().chain(self.active_city()).map(|city| city.id.clone()).collect();
        ids.dedup();
        ids
    }

    fn sync(&mut self, cx: &mut Cx<Act>) {
        let cities = &self.cities;
        let is_kept = |id: &str| cities.iter().any(|city| city.id == id);
        self.entries.keep(is_kept);
        self.problems.keep(is_kept);
        self.flying.keep(is_kept);
        if self.cities.is_empty() {
            self.sample = false;
        }
        self.active = self.active_city().map(|city| city.id.clone()).unwrap_or_default();
        let every = if self.cities.is_empty() { 0 } else { Prefs::read(cx).interval() * 60_000 };
        if every != self.every {
            self.every = every;
            let timer = cx.service::<TimerV1>();
            if every == 0 {
                cx.send(async move { timer.cancel(Caller::default(), Cancel { id: REFRESH.into() }).await.map(drop) });
            } else {
                cx.send(async move { timer.every(Caller::default(), Every { id: REFRESH.into(), millis: every }).await });
            }
        }
        self.sync_bar(cx);
    }

    fn sync_bar(&mut self, cx: &mut Cx<Act>) {
        let prefs = Prefs::read(cx);
        let lead = self.primary().filter(|_| prefs.on_bar);
        let Some((city, entry)) = lead.and_then(|city| Some((city, self.entries.get(&city.id)?))) else {
            if std::mem::take(&mut self.on_bar) {
                cx.hide_trail(BAR);
            }
            return;
        };
        let now = &entry.forecast.current;
        let (temp, cond) = (prefs.temp(now.temp), say::condition(now.code, true, cx));
        let name = cx.tf("bar.name", &[("place", &city.line()), ("cond", &cond), ("temp", &temp)]);
        let trail = Trail {
            icon: (prefs.bar_style != "temp").then(|| IconSource::Name(icon_of(now.code, now.day).to_owned())),
            text: if prefs.bar_style == "text" { format!("{cond} {temp}") } else { temp },
            name,
            level: Level::Ambient,
            ..Trail::default()
        };
        cx.trail(BAR, &trail);
        self.on_bar = true;
    }

    fn after(&self, id: &str, millis: u64, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerV1>();
        let request = After { id: id.to_owned(), millis, notice: None };
        cx.send(async move { timer.after(Caller::default(), request).await });
    }

    fn begin(&mut self, cx: &mut Cx<Act>) {
        if self.sample {
            let sample = sample_city(cx.locale().starts_with("zh"));
            if self.cities.first().is_some_and(|city| city.id != sample.id) {
                self.cities = vec![sample];
            }
        }
        self.sync(cx);
        for id in self.shown() {
            self.fetch_stale(&id, cx);
        }
    }

    fn import(&mut self, cx: &mut Cx<Act>) {
        let work = old::fetch(cx.service::<LegacyV1>(), cx.service::<FsV1>(), self.web(cx));
        cx.run(work, Act::Imported);
    }

    fn imported(&mut self, outcome: Result<Outcome, Failure>, cx: &mut Cx<Act>) {
        match outcome {
            Err(failure) => {
                eprintln!("the old weather settings could not be read: {}", failure.code);
                self.unreadable = true;
                self.old_tries += 1;
                let millis = if self.old_tries < 8 { 15_000 } else { 600_000 };
                self.after(OLD, millis, cx);
                return self.begin(cx);
            }
            Ok(Outcome::Nothing) if !self.touched => {
                self.cities = vec![sample_city(cx.locale().starts_with("zh"))];
                self.sample = true;
            }
            Ok(Outcome::Nothing | Outcome::Damaged) => {}
            Ok(Outcome::Loaded(old)) => {
                self.sample = old.sample && !self.touched;
                if !self.touched {
                    self.active = old.active;
                }
                let own = std::mem::take(&mut self.cities);
                let more = old.cities.into_iter().filter(|_| !(self.touched && old.sample));
                self.cities = keep_unique(own.into_iter().chain(more));
                for (id, entry) in old.entries.into_all() {
                    if !self.entries.has(&id) {
                        self.entries.put(&id, entry);
                    }
                }
            }
        }
        self.imported = true;
        self.unreadable = false;
        self.begin(cx);
    }

    fn retry_soon(&mut self, cx: &mut Cx<Act>) {
        if !self.retrying {
            self.retrying = true;
            let minutes = RETRY_MINUTES[self.failures.min(RETRY_MINUTES.len() - 1)];
            self.failures += 1;
            self.after(RETRY, minutes * 60_000, cx);
        }
    }

    fn fetched(&mut self, id: &str, turn: u64, result: Result<Found, Problem>, cx: &mut Cx<Act>) {
        if self.flying.get(id) != Some(&turn) {
            return;
        }
        self.flying.take(id);
        let Some(at) = self.cities.iter().position(|city| city.id == id) else { return };
        let found = match result {
            Ok(found) => found,
            Err(problem) => {
                let comes_back = matches!(problem, Problem::Sources(_));
                self.problems.put(id, problem);
                if comes_back {
                    self.retry_soon(cx);
                }
                return;
            }
        };
        let (now, new_id) = (cx.now_ms() as i64, found.city.id.clone());
        let before = self.entries.take(id).unwrap_or_default();
        self.problems.take(id);
        if new_id != id {
            if self.active == id {
                self.active.clone_from(&new_id);
            }
            if self.cities.iter().any(|city| city.id == new_id) {
                self.cities.remove(at);
            } else {
                self.cities[at] = found.city;
            }
        } else {
            self.cities[at].nmc_station_id = found.city.nmc_station_id;
        }
        let entry = Entry {
            forecast: found.forecast,
            source: Some(found.source),
            fell_back: found.fell_back,
            aqi: found.aqi.or(before.aqi),
            aqi_at: if Prefs::read(cx).air { Some(now) } else { before.aqi_at },
            fetched_at: now,
            rain_quiet: before.rain_quiet,
            extreme_quiet: before.extreme_quiet,
        };
        self.entries.put(&new_id, entry);
        if self.problems.all().iter().all(|(_, problem)| matches!(problem, Problem::NoPlace(_))) {
            self.failures = 0;
            if std::mem::take(&mut self.retrying) {
                let timer = cx.service::<TimerV1>();
                cx.send(async move { timer.cancel(Caller::default(), Cancel { id: RETRY.into() }).await.map(drop) });
            }
        }
        self.sync(cx);
        if self.primary().is_some_and(|city| city.id == new_id) {
            self.warn(&new_id, cx);
        }
    }

    fn warn(&mut self, id: &str, cx: &mut Cx<Act>) {
        let (prefs, now) = (Prefs::read(cx), cx.now_ms() as i64);
        let is_silent = prefs.quiet && is_quiet(self.local(now, cx), &prefs.quiet_from, &prefs.quiet_to);
        let place = self.primary().map(|city| city.name.clone()).unwrap_or_default();
        let Some(entry) = self.entries.get_mut(id) else { return };
        let banner = |title: &str, body: String, icon: &str, ttl_ms: u64| Banner {
            title: title.to_owned(),
            body,
            icon: Some(IconSource::Name(icon.to_owned())),
            tone: Tone::Info,
            on: Action::of(&Act::OpenPage),
            ttl_ms,
            ..Banner::default()
        };
        if prefs.rain_alert {
            match rain_of(&entry.forecast, prefs.lead_minutes) {
                Rain::Raining => entry.rain_quiet = entry.rain_quiet.max(now + RAINING_QUIET_MS),
                Rain::Coming(time) if !is_silent && entry.rain_quiet <= now => {
                    entry.rain_quiet = now + RAIN_QUIET_MS;
                    let body = cx.tf("alert.rainBody", &[("place", &place), ("time", &say::clock(&time, &prefs, cx))]);
                    let made = banner(cx.t("alert.rainTitle"), body, "cloud-rain", 10_000);
                    cx.banner(BANNER_RAIN, &made);
                }
                _ => {}
            }
        }
        if !prefs.extreme_alert || is_silent {
            return;
        }
        if let Some(hazard) = extreme_of(&entry.forecast, now, &entry.extreme_quiet) {
            entry.extreme_quiet.put(hazard.kind, now + EXTREME_QUIET_MS);
            let made = banner(cx.t("alert.extremeTitle"), say::hazard(&hazard, &place, &prefs, cx), "cloud-lightning", 12_000);
            cx.banner(BANNER_EXTREME, &made);
        }
    }

    fn add(&mut self, city: City, cx: &mut Cx<Act>) {
        if self.sample {
            self.cities.clear();
            self.sample = false;
        }
        let is_known = self.cities.iter().any(|known| known.id == city.id);
        if !is_known && self.cities.len() >= MAX_CITIES {
            return;
        }
        self.touched = true;
        self.active.clone_from(&city.id);
        let id = city.id.clone();
        if !is_known {
            self.cities.push(city);
        }
        self.sync(cx);
        if is_known { self.fetch_stale(&id, cx) } else { self.fetch(&id, true, cx) }
        if self.cities.len() >= MAX_CITIES
            && let Some(surface) = cx.surface().cloned()
        {
            self.search = Search { turn: self.search.turn + 1, ..Search::default() };
            cx.edit(&surface, SEARCH_INPUT, Edit::Clear);
        }
    }

    fn look_up(&mut self, cx: &mut Cx<Act>) {
        self.search.turn += 1;
        self.search.could_not_locate = false;
        self.search.problem = None;
        let (typed, turn) = (self.search.text.trim().to_owned(), self.search.turn);
        self.search.is_busy = !typed.is_empty();
        if typed.is_empty() {
            self.search.found = None;
            return;
        }
        let web = self.web(cx);
        cx.run(async move { places::search(&web, &typed).await }, move |found| Act::Searched(turn, found));
    }
}

impl Plugin for Weather {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::clock(), (), Act::Clock);
        self.last = Prefs::read(cx);
        if self.imported {
            self.begin(cx);
        } else {
            self.import(cx);
        }
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        match surface.point {
            Point::Widget => widget::view(self, env),
            Point::Settings => manage::view(self, env),
            _ if self.managing => manage::in_page(self, env),
            _ => page::view(self, env),
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        let now = Prefs::read(cx);
        let before = std::mem::replace(&mut self.last, now.clone());
        self.sync(cx);
        let Some(id) = self.active_city().map(|city| city.id.clone()) else { return };
        let days = self.entries.get(&id).map_or(0, |entry| entry.forecast.daily.len());
        let other_source = now.source != before.source || now.falls_back != before.falls_back;
        if other_source || (now.air && !before.air) || (now.days > before.days && days < now.days) || days == 0 {
            self.fetch(&id, true, cx);
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "refresh" {
            self.act(Act::Refresh, cx);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Refresh => {
                for id in self.shown() {
                    self.fetch(&id, false, cx);
                }
            }
            Act::Pick => {
                let picked = cx.value::<String>().filter(|id| self.cities.iter().any(|city| city.id == *id));
                if let Some(id) = picked {
                    self.active.clone_from(&id);
                    self.fetch_stale(&id, cx);
                }
            }
            Act::OpenPage => {
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.open(Caller::default(), IslandOpen { page: PAGE.to_owned() }).await });
            }
            Act::OpenSettings => {
                let island = cx.service::<IslandV1>();
                let asked = async move { island.settings(Caller::default(), IslandSettings::default()).await.is_ok() };
                cx.run(asked, Act::SettingsOpened);
            }
            Act::SettingsOpened(is_open) => self.managing = !is_open,
            Act::CloseManage => self.managing = false,
            Act::Sample => {
                if self.unreadable || !self.imported || (!self.cities.is_empty() && !self.sample) {
                    return;
                }
                let city = sample_city(cx.locale().starts_with("zh"));
                let id = city.id.clone();
                (self.cities, self.sample) = (vec![city], true);
                self.sync(cx);
                self.fetch(&id, true, cx);
            }
            Act::Type => {
                self.search.text = cx.value().unwrap_or_default();
                let typed = self.search.text.trim();
                if typed.is_empty() || typed.chars().count() >= if model::has_han(typed) { 2 } else { 3 } {
                    self.look_up(cx);
                }
            }
            Act::Search => {
                if let Some(typed) = cx.value::<String>() {
                    self.search.text = typed;
                }
                self.look_up(cx);
            }
            Act::Searched(turn, found) => {
                if turn == self.search.turn {
                    self.search.is_busy = false;
                    match found {
                        Ok(found) => self.search.found = Some(found),
                        Err(failures) => (self.search.found, self.search.problem) = (None, Some(failures)),
                    }
                }
            }
            Act::Locate => {
                if !std::mem::replace(&mut self.search.is_locating, true) {
                    self.search.could_not_locate = false;
                    cx.run(places::locate(self.web(cx)), |found| Act::Located(Box::new(found)));
                }
            }
            Act::Located(found) => {
                self.search.is_locating = false;
                match *found {
                    Ok(city) => self.add(city, cx),
                    Err(_) => self.search.could_not_locate = true,
                }
            }
            Act::Add(city) => self.add(*city, cx),
            Act::Remove(id) => {
                self.cities.retain(|city| city.id != id);
                (self.sample, self.touched) = (false, true);
                self.sync(cx);
                let active = self.active.clone();
                if !self.entries.has(&active) {
                    self.fetch(&active, false, cx);
                }
            }
            Act::Lead(id) => {
                if let Some(at) = self.cities.iter().position(|city| city.id == id) {
                    self.cities[..=at].rotate_right(1);
                    self.sync(cx);
                    if !self.entries.has(&id) {
                        self.fetch(&id, false, cx);
                    }
                }
            }
            Act::Due(due) => match due.id.as_str() {
                REFRESH => {
                    if let Some(id) = self.primary().map(|city| city.id.clone()) {
                        self.fetch_stale(&id, cx);
                    }
                }
                RETRY => {
                    self.retrying = false;
                    let failed = self.problems.all().iter().filter(|(_, problem)| matches!(problem, Problem::Sources(_)));
                    let ids: Vec<String> = failed.map(|(id, _)| id.clone()).chain(self.shown()).collect();
                    for id in ids {
                        if !self.is_loading(&id) {
                            self.fetch_stale(&id, cx);
                        }
                    }
                }
                OLD if !self.imported => self.import(cx),
                _ => {}
            },
            Act::Clock(now) => self.offset_min = Some(now.utc_offset_minutes),
            Act::Fetched(id, turn, result) => self.fetched(&id, turn, *result, cx),
            Act::Imported(outcome) => self.imported(outcome, cx),
        }
    }
}

fuyu_plugin::export!(Weather);

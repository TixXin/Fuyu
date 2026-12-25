mod fetch;
pub mod model;
pub mod old;
mod page;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use fuyu_contracts_island::{IslandV1, Settings as IslandSettings};
use fuyu_plugin::api::{Caller, Edit, Failure};
use fuyu_plugin::view::{Banner, IconSource, Level, Trail};
use fuyu_plugin::{Closed, Cx, Env, Node, Plugin, Point, Row, Surface, Texts};
use fuyu_system_base::timer::{Cancel, Due, Every, TimerV1};
use fuyu_system_data::fs::FsV1;
use fuyu_system_integration::shell::{Open, ShellIntegrationV1};
use fuyu_system_legacy::LegacyV1;
use fuyu_system_net::net::NetV1;
use serde::{Deserialize, Serialize};

use crate::fetch::{Answer, Outcome, Problem, Query, Rate};
use crate::model::{Issue, MAX_REPOS, SAMPLE_REPO, SOFT_REFRESH_MS, interval_minutes, labels, parse_repo, same_repo};
pub use crate::page::{ADD, FILTER, LIST};

pub const BAR: &str = "count";
pub const NOTICE: &str = "new";
const TICK: &str = "refresh";
const NOTICE_MS: u64 = 8_000;

#[derive(Debug, Default)]
pub struct Group {
    issues: Vec<Issue>,
    more: bool,
    problem: Option<Problem>,
    loaded: bool,
    etag: Option<String>,
    newest: Option<u64>,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Issues {
    repos: Vec<String>,
    sample: bool,
    imported: bool,
    #[serde(skip)]
    groups: BTreeMap<String, Group>,
    #[serde(skip)]
    queue: VecDeque<String>,
    #[serde(skip)]
    fetching: bool,
    #[serde(skip)]
    again: bool,
    #[serde(skip)]
    rate: Option<Rate>,
    #[serde(skip)]
    done_at: u64,
    #[serde(skip)]
    query: String,
    #[serde(skip)]
    pulls: bool,
    #[serde(skip)]
    minutes: u64,
    #[serde(skip)]
    filter: String,
    #[serde(skip)]
    expanded: BTreeSet<String>,
    #[serde(skip)]
    checking: bool,
    #[serde(skip)]
    draft: String,
    #[serde(skip)]
    add_surface: Option<Surface>,
    #[serde(skip)]
    add_problem: String,
    #[serde(skip)]
    on_bar: bool,
    #[serde(skip)]
    banner_up: bool,
}

impl Default for Issues {
    fn default() -> Self {
        Self {
            repos: vec![SAMPLE_REPO.to_owned()],
            sample: true,
            imported: false,
            groups: BTreeMap::new(),
            queue: VecDeque::new(),
            fetching: false,
            again: false,
            rate: None,
            done_at: 0,
            query: String::new(),
            pulls: false,
            minutes: 0,
            filter: String::new(),
            expanded: BTreeSet::new(),
            checking: false,
            draft: String::new(),
            add_surface: None,
            add_problem: String::new(),
            on_bar: false,
            banner_up: false,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Refresh,
    Settings,
    Open(String),
    More(String),
    Filter,
    Draft,
    Add,
    Remove(String),
    Sample,
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Fetched(Box<Answer>),
    #[serde(skip)]
    Found(Result<String, Problem>),
    #[serde(skip)]
    Imported(Result<old::Old, Failure>),
    #[serde(skip)]
    Carried(Result<(), Failure>),
}

fn query_key(env: &Env) -> String {
    format!("{}|{}", env.setting::<String>("sort"), labels(&env.setting::<String>("labels")).join(","))
}

impl Plugin for Issues {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.point == Point::Settings { page::settings(self, env) } else { page::page(self, env) }
    }

    fn rows(&self, _surface: &Surface, list: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
        if list == LIST { page::rows(self, env, from, to) } else { Vec::new() }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.query = query_key(cx);
        self.pulls = cx.setting("includePulls");
        cx.watch(TimerV1::due(), (), Act::Due);
        self.arm(cx);
        if self.repos.is_empty() || !cx.setting::<bool>("showInBar") {
            cx.hide_trail(BAR);
        }
        self.refresh(cx);
        if !self.imported {
            let work = old::fetch(cx.service::<LegacyV1>(), cx.service::<FsV1>());
            cx.run(work, Act::Imported);
        }
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        let due = cx.now_ms().saturating_sub(self.done_at) >= SOFT_REFRESH_MS;
        if visible && surface.point == Point::IslandPage && due && !self.fetching && cx.setting("refreshOnOpen") {
            self.refresh(cx);
        }
    }

    fn banner_closed(&mut self, id: &str, _why: Closed, _cx: &mut Cx<Act>) {
        if id == NOTICE {
            self.banner_up = false;
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "refresh" {
            self.refresh(cx);
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        let query = query_key(cx);
        let pulls: bool = cx.setting("includePulls");
        let other = query != self.query;
        if other {
            self.groups.clear();
            self.query = query;
        }
        if other || self.pulls != pulls {
            self.pulls = pulls;
            self.groups.values_mut().for_each(|group| group.etag = None);
            if self.fetching {
                self.again = true;
            } else {
                self.refresh(cx);
            }
        }
        if !cx.setting::<bool>("notifyNew") {
            self.hide_notice(cx);
        }
        self.arm(cx);
        self.show_bar(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Refresh => self.refresh(cx),
            Act::Due(due) if due.id == TICK => self.refresh(cx),
            Act::Due(_) => {}
            Act::Settings => {
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.settings(Caller::default(), IslandSettings::default()).await });
            }
            Act::Open(url) if url.starts_with("https://") || url.starts_with("http://") => {
                let service = cx.service::<ShellIntegrationV1>();
                cx.send(async move { service.open(Caller::default(), Open { target: url }).await });
            }
            Act::Open(_) => {}
            Act::More(repo) => {
                if !self.expanded.remove(&repo) {
                    self.expanded.insert(repo);
                }
            }
            Act::Filter => self.filter = cx.value().unwrap_or_default(),
            Act::Draft => self.draft = cx.value().unwrap_or_default(),
            Act::Add => self.add(cx),
            Act::Remove(repo) => {
                self.repos.retain(|known| *known != repo);
                self.groups.remove(&repo);
                self.sample = false;
                if self.repos.is_empty() {
                    self.hide_notice(cx);
                }
                self.arm(cx);
                self.show_bar(cx);
            }
            Act::Sample => {
                self.repos = vec![SAMPLE_REPO.to_owned()];
                self.sample = true;
                self.arm(cx);
                self.refresh(cx);
            }
            Act::Fetched(answer) => self.fetched(*answer, cx),
            Act::Found(found) => self.found(found, cx),
            Act::Imported(Ok(old)) if !self.imported => self.take_old(old, cx),
            Act::Carried(Ok(())) => self.imported = true,
            Act::Imported(Ok(_)) => {}
            Act::Imported(Err(failure)) | Act::Carried(Err(failure)) => {
                eprintln!("the old GitHub Issues settings were not brought over: {}", failure.code);
            }
        }
    }
}

impl Issues {
    fn group(&self, repo: &str) -> Option<&Group> {
        self.groups.get(repo)
    }

    fn take_old(&mut self, old: old::Old, cx: &mut Cx<Act>) {
        let untouched = self.sample && self.repos == [SAMPLE_REPO];
        if let Some((repos, sample)) = old.list.filter(|_| untouched) {
            self.repos = repos;
            self.sample = sample;
            self.groups.clear();
            self.arm(cx);
            self.show_bar(cx);
            if self.fetching {
                self.again = true;
            } else {
                self.refresh(cx);
            }
        }
        if old.settings.is_empty() {
            self.imported = true;
            return;
        }
        let legacy = cx.service::<LegacyV1>();
        let carried = async move { legacy.adopt_settings(Caller::default(), old.settings).await.map(drop) };
        cx.run(carried, Act::Carried);
    }

    fn loading(&self) -> bool {
        self.fetching
    }

    fn arm(&mut self, cx: &mut Cx<Act>) {
        let minutes = if self.repos.is_empty() { 0 } else { interval_minutes(cx.setting("refreshMinutes"), self.repos.len()) };
        if minutes == self.minutes {
            return;
        }
        self.minutes = minutes;
        let service = cx.service::<TimerV1>();
        if minutes == 0 {
            let request = Cancel { id: TICK.to_owned() };
            cx.send(async move { service.cancel(Caller::default(), request).await.map(drop) });
        } else {
            let request = Every { id: TICK.to_owned(), millis: minutes * 60_000 };
            cx.send(async move { service.every(Caller::default(), request).await });
        }
    }

    fn refresh(&mut self, cx: &mut Cx<Act>) {
        if !self.fetching {
            self.queue = self.repos.iter().cloned().collect();
            self.next(cx);
        }
    }

    fn next(&mut self, cx: &mut Cx<Act>) {
        while let Some(repo) = self.queue.pop_front() {
            if self.rate.is_some_and(|rate| rate.remaining == 0 && cx.now_ms() < rate.reset_ms) {
                self.groups.entry(repo).or_default().problem = Some(Problem::Rate);
                continue;
            }
            let query = Query {
                etag: self.group(&repo).and_then(|group| group.etag.clone()),
                sort: cx.setting("sort"),
                labels: labels(&cx.setting::<String>("labels")),
                include_pulls: self.pulls,
                repo,
            };
            let service = cx.service::<NetV1>();
            let key = self.query.clone();
            self.fetching = true;
            cx.run(fetch::issues(service, query, key), |answer| Act::Fetched(Box::new(answer)));
            return;
        }
        self.fetching = false;
        self.done_at = cx.now_ms();
        if std::mem::take(&mut self.again) {
            self.refresh(cx);
        }
    }

    fn fetched(&mut self, answer: Answer, cx: &mut Cx<Act>) {
        self.rate = answer.rate.or(self.rate);
        if answer.key == self.query && self.repos.contains(&answer.repo) {
            self.take(answer.repo, answer.outcome, cx);
            self.show_bar(cx);
        }
        self.next(cx);
    }

    fn take(&mut self, repo: String, outcome: Outcome, cx: &mut Cx<Act>) {
        let mut group = self.groups.remove(&repo).unwrap_or_default();
        let mut name = repo;
        match outcome {
            Outcome::Unchanged => {
                group.problem = None;
                group.loaded = true;
            }
            Outcome::Failed(problem) => {
                if problem == Problem::Missing {
                    group = Group { newest: group.newest, ..Group::default() };
                }
                group.problem = Some(problem);
            }
            Outcome::Fetched { issues, more, etag, moved_to } => {
                if let Some(moved) = moved_to.filter(|moved| !same_repo(moved, &name)) {
                    let before = self.repos.len();
                    name = self.rename(&name, moved);
                    if self.repos.len() != before {
                        self.arm(cx);
                    }
                }
                if let Some(seen) = group.newest
                    && cx.setting("notifyNew")
                    && let Some(issue) = issues.iter().find(|issue| issue.number > seen && (self.pulls || !issue.pull))
                {
                    let banner = Banner {
                        title: cx.tf("notice.title", &[("repo", &name)]),
                        body: format!("#{} {}", issue.number, issue.title),
                        icon: Some(IconSource::Name("circle-dot".to_owned())),
                        ttl_ms: NOTICE_MS,
                        ..Banner::default()
                    };
                    cx.banner(NOTICE, &banner);
                    self.banner_up = true;
                }
                let highest = issues.iter().map(|issue| issue.number).max().unwrap_or(0);
                let newest = Some(group.newest.unwrap_or(0).max(highest));
                group = Group { issues, more, problem: None, loaded: true, etag, newest };
            }
        }
        if self.repos.contains(&name) {
            self.groups.insert(name, group);
        }
    }

    fn rename(&mut self, from: &str, to: String) -> String {
        if self.repos.iter().any(|known| same_repo(known, &to)) {
            self.repos.retain(|known| known != from);
        } else {
            self.repos.iter_mut().filter(|known| *known == from).for_each(|known| known.clone_from(&to));
        }
        to
    }

    fn add(&mut self, cx: &mut Cx<Act>) {
        let written: String = cx.value().unwrap_or_else(|| self.draft.clone());
        let Some(repo) = parse_repo(&written) else {
            self.add_problem = cx.t("problem.format").to_owned();
            return;
        };
        if let Some(refusal) = self.refusal(&repo) {
            self.add_problem = cx.t(refusal).to_owned();
            return;
        }
        if self.checking {
            return;
        }
        self.checking = true;
        self.add_surface = cx.surface().cloned();
        self.add_problem.clear();
        let service = cx.service::<NetV1>();
        cx.run(fetch::find(service, repo), Act::Found);
    }

    fn refusal(&self, repo: &str) -> Option<&'static str> {
        let own = |known: &&String| !(self.sample && known.as_str() == SAMPLE_REPO);
        if self.repos.iter().filter(own).any(|known| same_repo(known, repo)) {
            Some("problem.duplicate")
        } else if self.repos.iter().filter(own).count() >= MAX_REPOS {
            Some("repo.full")
        } else {
            None
        }
    }

    fn found(&mut self, found: Result<String, Problem>, cx: &mut Cx<Act>) {
        self.checking = false;
        let surface = self.add_surface.take().or_else(|| cx.surface().cloned());
        let repo = match found {
            Ok(repo) => repo,
            Err(Problem::Other(why)) => {
                self.add_problem = cx.tf("problem.unchecked", &[("why", &why)]);
                return;
            }
            Err(problem) => {
                self.add_problem = page::problem_text(&problem, cx);
                return;
            }
        };
        if let Some(refusal) = self.refusal(&repo) {
            self.add_problem = cx.t(refusal).to_owned();
            return;
        }
        if std::mem::take(&mut self.sample) {
            self.repos.retain(|known| known != SAMPLE_REPO);
        }
        self.repos.push(repo.clone());
        self.draft.clear();
        if let Some(surface) = surface {
            cx.edit(&surface, ADD, Edit::Clear);
        }
        self.arm(cx);
        self.queue.push_back(repo);
        if !self.fetching {
            self.next(cx);
        }
    }

    fn hide_notice(&mut self, cx: &mut Cx<Act>) {
        if std::mem::take(&mut self.banner_up) {
            cx.hide_banner(NOTICE);
        }
    }

    fn show_bar(&mut self, cx: &mut Cx<Act>) {
        let loaded: Vec<&Group> = self.repos.iter().filter_map(|repo| self.group(repo)).filter(|group| group.loaded).collect();
        if loaded.is_empty() || !cx.setting::<bool>("showInBar") {
            if std::mem::take(&mut self.on_bar) {
                cx.hide_trail(BAR);
            }
            return;
        }
        let count: usize = loaded.iter().map(|group| group.issues.iter().filter(|issue| self.pulls || !issue.pull).count()).sum();
        let number = format!("{count}{}", if loaded.iter().any(|group| group.more) { "+" } else { "" });
        let trail = Trail {
            icon: Some(IconSource::Name("circle-dot".to_owned())),
            name: cx.tf("bar.name", &[("n", &number)]),
            text: number,
            level: Level::Ambient,
            ..Trail::default()
        };
        cx.trail(BAR, &trail);
        self.on_bar = true;
    }
}

fuyu_plugin::export!(Issues);

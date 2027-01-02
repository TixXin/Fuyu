use fuyu_plugin::sort_few;
use fuyu_contracts_agents::{
    Session, Status,
    approvals::Decide,
    harness::{HarnessV1, Rules, Setup, Wish},
};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts, Watch, api::Caller, view::text};
use fuyu_system_base::timer::{Due, TimerV1, Wait};
use fuyu_system_data::fs::{FsV1, State, Stat, Watch as Follow};
use fuyu_system_legacy::LegacyV1;
use fuyu_system_relay::{Asked, Gone, RelayV1, Reply, Told, code};
use serde::{Deserialize, Serialize};
use std::{
    marker::PhantomData,
};

use crate::{
    map::{self, Map},
    borrowed::borrowed,
    card::{Card, Kind, Verdict},
    crew::{agents, listen, moved, places},
    files::{CHANGED, Found},
    harness::{Harness, Helper, HookContext, Known, Uninstall},
    hook::{Body, first_line, typed},
    host,
    old,
    report::{Elsewhere, Part},
    scan::{self, Scanned, Stamp, WINDOW_MS},
    sessions, upkeep,
};

const SETTLE_MS: u64 = 2_000;
const RULES_WITHIN_MS: u64 = 5_000;
const LEARN_AT_START: usize = 12;

/// Where the configuration file and the relay program are.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Place {
    path: String,
    program: String,
}

/// The plugin of one agent: its sessions, the requests that wait and the hooks. It draws nothing; the
/// AI sessions plugin does.
#[derive(Default, Serialize, Deserialize)]
#[serde(default, bound = "H: Harness")]
pub struct Desk<H> {
    version: crate::state::Version,
    #[serde(deserialize_with = "fuyu_plugin::api::read_items")]
    pub(crate) sessions: Vec<Session>,
    wanted: bool,
    wrote_for: String,
    config_env: String,
    pub(crate) kept: Vec<String>,
    pub(crate) heard: bool,
    folder_taken: bool,
    #[serde(skip)]
    stamps: Map<Vec<Stamp>>,
    #[serde(skip)]
    followed: Option<(Watch, String)>,
    #[serde(skip)]
    scanning: bool,
    #[serde(skip)]
    scan_again: bool,
    #[serde(skip)]
    scan_soon: bool,
    #[serde(skip)]
    scan_folder: String,
    #[serde(skip)]
    pub(crate) cards: Vec<Card>,
    #[serde(skip)]
    pub(crate) approve: Option<bool>,
    #[serde(skip)]
    early: Vec<Asked>,
    #[serde(skip)]
    listed: bool,
    #[serde(skip)]
    pub(crate) late: Vec<Decide>,
    #[serde(skip)]
    later: Option<Wish>,
    #[serde(skip)]
    pub(crate) hooks: Found,
    #[serde(skip)]
    home: String,
    #[serde(skip)]
    place: Place,
    #[serde(skip)]
    pub(crate) busy: bool,
    #[serde(skip)]
    resume: bool,
    #[serde(skip)]
    pub(crate) trouble: String,
    #[serde(skip)]
    pub(crate) taken: bool,
    #[serde(skip)]
    looking: Vec<String>,
    #[serde(skip)]
    learning: Vec<String>,
    #[serde(skip)]
    helping: Vec<String>,
    #[serde(skip)]
    named: Vec<String>,
    #[serde(skip)]
    pub(crate) alarm: Option<u64>,
    #[serde(skip)]
    pub(crate) elsewhere: Elsewhere,
    #[serde(skip)]
    harness: PhantomData<H>,
}

fn failed(cx: &Cx<Act>, trouble: String) -> String {
    let reason = if trouble == CHANGED { cx.t("hooks.changed").to_owned() } else { trouble };
    cx.tf("hooks.failed", &[("reason", &reason)])
}

/// What can happen to a [`Desk`].
#[derive(Serialize, Deserialize)]
pub enum Act {
    Asked(Asked),
    Pending(Vec<Asked>),
    #[serde(skip)]
    Rules(Rules),
    NoRules,
    Told(Told),
    Gone(Gone),
    Placed(Result<(String, Place, bool), String>),
    Checked(Found),
    Resume(bool),
    #[serde(skip)]
    Setup(Setup),
    Installed(Result<Vec<String>, String>),
    Uninstalled(Result<(), String>),
    Decided { id: String, verdict: Verdict, failure: Option<String> },
    #[serde(skip)]
    Remote(Decide),
    Trouble(String),
    Taken,
    Listened(bool),
    Holders,
    Linked {
        id: String,
        link: String,
        #[serde(default)]
        parent_id: String,
        #[serde(default)]
        title: String,
    },
    Known {
        id: String,
        known: Known,
        #[serde(default)]
        link: String,
    },
    Helped { id: String, helper: Option<Helper> },
    Due(Due),
    Wanted,
    #[serde(skip)]
    Reported { what: Part, revision: u64, success: bool },
    #[serde(skip)]
    RetryReport,
    #[serde(skip)]
    Later,
    Changed,
    Scan,
    Scanned(Scanned),
}

impl<H: Harness> Plugin for Desk<H> {
    type Act = Act;

    const TEXT: Texts = H::TEXT;

    fn view(&self, _surface: &Surface, _env: &Env) -> Node {
        text("").into()
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(RelayV1::asked(), (), Act::Asked);
        cx.watch(RelayV1::told(), (), Act::Told);
        cx.watch(RelayV1::gone(), (), Act::Gone);
        cx.watch(RelayV1::holders(), (), |()| Act::Holders);
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(HarnessV1::wanted(), (), |()| Act::Wanted);
        cx.watch(HarnessV1::decide(), (), Act::Remote);
        cx.watch(HarnessV1::setup(), (), Act::Setup);
        cx.watch(HarnessV1::rules(), (), Act::Rules);
        if H::APPROVES {
            let timer = cx.service::<TimerV1>();
            cx.run(async move { timer.wait(Caller::default(), Wait::new(RULES_WITHIN_MS)).await.is_ok() }, |_| Act::NoRules);
        }
        let relay = cx.service::<RelayV1>();
        cx.run(
            async move {
                listen::<H>(&*relay).await?;
                relay.pending(Caller::default(), ()).await
            },
            |found| match found {
                Ok(waiting) => Act::Pending(waiting),
                Err(failure) if failure.code == code::TAKEN => Act::Taken,
                Err(failure) => Act::Trouble(failure.to_string()),
            },
        );
        self.resume = true;
        self.locate(cx);
        for session in &mut self.sessions {
            if !session.title.is_empty() && typed(&session.title).trim().is_empty() {
                session.title.clear();
            }
        }
        let open: Vec<String> = self.sessions.iter().filter(|one| !one.ended && one.parent_id.is_empty()).map(|one| one.id.clone()).collect();
        open.iter().rev().take(LEARN_AT_START).for_each(|id| self.learn(id, cx));
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.check(cx);
        self.scan(cx);
        self.show(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Asked(asked) => {
                self.taken = false;
                self.heard = true;
                self.asked(asked, cx);
            }
            Act::Pending(waiting) => {
                waiting.into_iter().for_each(|asked| self.asked(asked, cx));
                self.listed = true;
                self.catch_up(cx);
            }
            Act::Rules(rules) => self.switch(rules.approve, cx),
            Act::NoRules => {
                if self.approve.is_none() {
                    self.switch(false, cx);
                }
            }
            Act::Told(told) => {
                self.taken = false;
                self.told(told, cx);
            }
            Act::Holders => self.listen_again(cx),
            Act::Gone(gone) => {
                self.early.retain(|asked| asked.id != gone.id);
                self.cards.retain(|card| card.asked.id != gone.id);
            }
            Act::Placed(Ok((home, place, folder_taken))) => {
                self.folder_taken = folder_taken;
                self.home = home;
                self.place = place;
                self.check(cx);
                self.scan(cx);
                if let Some(wish) = self.later.take() {
                    self.wish(wish, cx);
                }
            }
            Act::Placed(Err(trouble)) => self.trouble = trouble,
            Act::Trouble(trouble) => {
                self.trouble = trouble;
                self.listed = true;
                self.catch_up(cx);
            }
            Act::Taken => {
                self.taken = true;
                self.listed = true;
                self.catch_up(cx);
            }
            Act::Listened(taken) => self.taken = taken,
            Act::Checked(found) => {
                self.hooks = found;
                if found == Found::Ours && self.wanted {
                    self.wrote_for.clone_from(&self.place.program);
                }
                if std::mem::take(&mut self.resume) && self.wanted {
                    match found {
                        Found::Missing => self.resume_where_the_folder_is(cx),
                        Found::Partial => self.follow_the_relay(cx),
                        _ => {}
                    }
                }
            }
            Act::Resume(there) => {
                if there && self.wanted {
                    self.install(cx);
                }
            }
            Act::Setup(setup) if setup.is_for(agents::<H>()[0]) => self.wish(setup.wish, cx),
            Act::Setup(_) => {}
            Act::Installed(done) => {
                self.busy = false;
                match done {
                    Ok(taken) => {
                        self.trouble.clear();
                        self.wanted = true;
                        self.wrote_for.clone_from(&self.place.program);
                        if !taken.is_empty() {
                            self.kept = taken;
                        }
                    }
                    Err(trouble) => self.trouble = failed(cx, trouble),
                }
                self.check(cx);
            }
            Act::Uninstalled(done) => {
                self.busy = false;
                match done {
                    Ok(()) => {
                        self.trouble.clear();
                        self.kept.clear();
                    }
                    Err(trouble) => self.trouble = failed(cx, trouble),
                }
                self.check(cx);
            }
            Act::Decided { id, verdict, failure } => self.landed(&id, verdict, failure, cx),
            Act::Remote(decide) => self.remote(decide, cx),
            Act::Linked { id, link, parent_id, title } => {
                map::take(&mut self.looking, &id);
                if let Some(session) = self.sessions.iter_mut().find(|one| one.id == id) {
                    if !link.is_empty() {
                        session.link = link;
                    }
                    if !parent_id.is_empty() && parent_id != id {
                        session.parent_id = parent_id;
                    }
                    if !title.trim().is_empty() {
                        session.title = first_line(&title, sessions::TITLE);
                    }
                }
                self.learn(&id, cx);
            }
            Act::Known { id, known, link } => {
                map::take(&mut self.learning, &id);
                self.learned(&id, &known, &link);
            }
            Act::Helped { id, helper } => {
                map::take(&mut self.helping, &id);
                if let Some(helper) = helper {
                    sessions::helped(&mut self.sessions, &id, &helper, cx.now_ms());
                }
            }
            Act::Due(due) => {
                if due.id == upkeep::ALARM {
                    self.alarm = None;
                }
            }
            Act::Wanted => self.elsewhere.request_all(),
            Act::Reported { what, revision, success } => return self.reported(what, revision, success, cx),
            Act::RetryReport => return self.report(cx),
            Act::Later => return self.report_later(cx),
            Act::Changed => self.changed(cx),
            Act::Scan => {
                self.scan_soon = false;
                self.scan(cx);
            }
            Act::Scanned(scanned) => self.scanned(scanned, cx),
        }
        self.show(cx);
    }
}

impl<H: Harness> Desk<H> {
    pub(crate) fn card(&mut self, id: &str) -> Option<&mut Card> {
        self.cards.iter_mut().find(|card| card.asked.id == id)
    }

    pub(crate) fn is_ready(&self) -> bool {
        self.listed && (self.approve.is_some() || !H::APPROVES)
    }

    fn catch_up(&mut self, cx: &mut Cx<Act>) {
        if self.is_ready() {
            std::mem::take(&mut self.late).into_iter().for_each(|decide| self.remote(decide, cx));
        }
    }

    fn wish(&mut self, wish: Wish, cx: &mut Cx<Act>) {
        match wish {
            Wish::Check => {
                self.locate(cx);
                self.listen_again(cx);
            }
            Wish::Install | Wish::Uninstall if self.place.path.is_empty() => self.later = Some(wish),
            Wish::Install => self.install(cx),
            Wish::Uninstall => self.uninstall(cx),
            _ => {}
        }
    }

    fn listen_again(&mut self, cx: &mut Cx<Act>) {
        let relay = cx.service::<RelayV1>();
        cx.run(
            async move { listen::<H>(&*relay).await },
            |listened| Act::Listened(listened.is_err_and(|failure| failure.code == code::TAKEN)),
        );
    }

    fn path(&self, env: &Env) -> String {
        let configured: String = env.setting("configDir");
        H::path(&configured, &places::<H>(env, &self.config_env), &self.home)
    }

    fn locate(&mut self, cx: &mut Cx<Act>) {
        let (relay, fs) = (cx.service::<RelayV1>(), cx.service::<FsV1>());
        let owed = H::OLD_FOLDER
            .filter(|_| !self.folder_taken)
            .map(|agent| (agent, cx.service::<LegacyV1>()));
        let settled = self.folder_taken;
        cx.run(
            async move {
                let dirs = fs.known_dirs(Caller::default(), ()).await?;
                let program = relay.program(Caller::default(), ()).await?;
                let home = dirs.home.unwrap_or_default();
                let taken = match owed {
                    Some((agent, legacy)) => old::take_folder(legacy, fs, agent, &home).await,
                    None => settled,
                };
                Ok::<_, Failure>((home, Place { path: String::new(), program: program.path }, taken))
            },
            |found| Act::Placed(found.map_err(|failure| failure.to_string())),
        );
    }

    fn scan(&mut self, cx: &mut Cx<Act>) {
        if H::RECORDS.is_empty() || self.home.is_empty() {
            return;
        }
        if self.scanning {
            self.scan_again = true;
            return;
        }
        self.scanning = true;
        let configured: String = cx.setting("configDir");
        let folder = H::folder(&configured, &places::<H>(cx, &self.config_env), &self.home);
        if folder != self.scan_folder {
            self.stamps.clear();
            self.scan_folder.clone_from(&folder);
        }
        let since = cx.now_ms().saturating_sub(WINDOW_MS);
        let (fs, timer) = (cx.service::<FsV1>(), cx.service::<TimerV1>());
        cx.run(scan::scan::<H>(fs, timer, folder, since, self.stamps.clone()), Act::Scanned);
    }

    fn scanned(&mut self, scanned: Scanned, cx: &mut Cx<Act>) {
        self.scanning = false;
        self.follow((scanned.present && H::FOLLOWS).then(|| format!("{}/{}", scanned.folder, H::RECORDS)), cx);
        self.stamps = scanned.stamps;
        let now = cx.now_ms();
        let found: Vec<String> = scanned.found.iter().map(|one| one.id.clone()).collect();
        scan::merge(&mut self.sessions, scanned.found, now);
        if H::LINKS {
            found.iter().for_each(|id| self.find_link(id, cx));
        }
        let settled = self.sessions.iter().filter(|one| one.parent_id.is_empty() && (one.facts.is_empty() || one.status != Status::Working) && found.contains(&one.id));
        let mut settled: Vec<(u64, String)> = settled.map(|one| (one.updated_ms, one.id.clone())).collect();
        sort_few(&mut settled, |one, other| other.cmp(one));
        settled.iter().take(LEARN_AT_START).for_each(|(_, id)| self.learn(id, cx));
        let helpers: Vec<String> = self.sessions.iter().filter(|one| sessions::runs_for_another(one) || sessions::is_bare(one)).map(|one| one.id.clone()).collect();
        helpers.iter().for_each(|id| self.ask_helper(id, cx));
        for card in &self.cards {
            sessions::set(&mut self.sessions, &card.body.session_id, Status::Waiting, now);
        }
        if std::mem::take(&mut self.scan_again) {
            self.scan(cx);
        }
    }

    fn follow(&mut self, path: Option<String>, cx: &mut Cx<Act>) {
        if self.followed.as_ref().map(|(_, followed)| followed) == path.as_ref() {
            return;
        }
        if let Some((watch, _)) = self.followed.take() {
            cx.unwatch(watch);
        }
        if let Some(path) = path {
            let follow = Follow::new().with_path(path.clone()).with_recursive(true);
            self.followed = Some((cx.watch(FsV1::changed(), follow, |_| Act::Changed), path));
        }
    }

    fn changed(&mut self, cx: &mut Cx<Act>) {
        if std::mem::replace(&mut self.scan_soon, true) {
            return;
        }
        let timer = cx.service::<TimerV1>();
        cx.run(async move { timer.wait(Caller::default(), Wait::new(SETTLE_MS)).await.is_ok() }, |_| Act::Scan);
    }

    fn check(&mut self, cx: &mut Cx<Act>) {
        if self.home.is_empty() || self.place.program.is_empty() {
            return;
        }
        self.place.path = self.path(cx);
        let (fs, path, program) = (cx.service::<FsV1>(), self.place.path.clone(), self.place.program.clone());
        cx.run(H::check(HookContext::new(fs, cx.service::<RelayV1>(), path, program)), Act::Checked);
    }

    fn resume_where_the_folder_is(&mut self, cx: &mut Cx<Act>) {
        let fs = cx.service::<FsV1>();
        let folder = self.place.path.rsplit_once('/').map_or_else(String::new, |(folder, _)| folder.to_owned());
        cx.run(
            async move {
                let found = fs.stat(Caller::default(), Stat::new(vec![folder])).await;
                found.is_ok_and(|found| found.first().is_some_and(|status| status.state == State::Present))
            },
            Act::Resume,
        );
    }

    fn follow_the_relay(&mut self, cx: &mut Cx<Act>) {
        if self.wrote_for.is_empty() || self.wrote_for == self.place.program {
            return;
        }
        let (fs, path, before) = (cx.service::<FsV1>(), self.place.path.clone(), self.wrote_for.clone());
        cx.run(
            async move {
                let content = crate::files::read(&*fs, &path).await;
                content.is_ok_and(|content| content.is_some_and(|content| crate::files::names(&content, &before)))
            },
            Act::Resume,
        );
    }

    fn install(&mut self, cx: &mut Cx<Act>) {
        if self.busy || self.place.path.is_empty() {
            return;
        }
        self.busy = true;
        self.heard = false;
        let (fs, relay) = (cx.service::<FsV1>(), cx.service::<RelayV1>());
        let work = H::install(HookContext::new(fs, relay, self.place.path.clone(), self.place.program.clone()));
        cx.run(work, Act::Installed);
    }

    fn uninstall(&mut self, cx: &mut Cx<Act>) {
        if self.busy || self.place.path.is_empty() {
            return;
        }
        self.busy = true;
        self.wanted = false;
        let fs = cx.service::<FsV1>();
        let work = H::uninstall(Uninstall::new(fs, self.place.path.clone(), self.place.program.clone(), self.kept.clone()));
        cx.run(work, Act::Uninstalled);
    }

    fn asked(&mut self, asked: Asked, cx: &mut Cx<Act>) {
        if self.card(&asked.id).is_some() || self.early.iter().any(|one| one.id == asked.id) {
            return;
        }
        match self.approve {
            None if H::APPROVES => return self.early.push(asked),
            Some(false) => return self.respond(asked.id, asked.digest, Reply::Silent, cx),
            _ => {}
        }
        let read = Card::read(asked.clone(), H::body).filter(|_| !borrowed(H::AGENT, &asked.body, &asked.ancestors));
        let Some(mut card) = read else {
            self.respond(asked.id, asked.digest, Reply::Silent, cx);
            return;
        };
        card.own = H::OWN_ANSWERS;
        card.words = H::answer;
        let now = cx.now_ms();
        sessions::set(&mut self.sessions, &card.body.session_id, Status::Waiting, now);
        if let Some(session) = self.sessions.iter_mut().find(|one| one.id == card.body.session_id) {
            session.ended = false;
            session.detail = first_line(&format!("{} {}", card.body.tool_name, card.text()), 100);
            if !card.body.cwd.is_empty() {
                session.folder.clone_from(&card.body.cwd);
            }
        }
        host::place(&mut self.sessions, &card.body.session_id, &card.asked.ancestors, &card.asked.env);
        self.tag(&card.body.session_id, &card.asked.args);
        self.find_link(&card.body.session_id, cx);
        self.cards.push(card);
        sort_few(&mut self.cards, |a, b| (a.asked.arrived_ms, &a.asked.id).cmp(&(b.asked.arrived_ms, &b.asked.id)));
    }

    fn switch(&mut self, on: bool, cx: &mut Cx<Act>) {
        self.approve = Some(on);
        if !on {
            for card in std::mem::take(&mut self.cards) {
                self.respond(card.asked.id, card.asked.digest, Reply::HandBack, cx);
            }
        }
        std::mem::take(&mut self.early).into_iter().for_each(|asked| self.asked(asked, cx));
        self.catch_up(cx);
    }

    fn tag(&mut self, session: &str, args: &[String]) {
        let Some(agent) = args.first().filter(|agent| H::AGENTS.contains(&agent.as_str())) else { return };
        if let Some(one) = self.sessions.iter_mut().find(|one| one.id == session) {
            one.agent.clone_from(agent);
        }
    }

    fn respond(&mut self, id: String, digest: String, reply: Reply, cx: &mut Cx<Act>) {
        let relay = cx.service::<RelayV1>();
        cx.send(async move { relay.respond(Caller::default(), fuyu_system_relay::Respond::new(id, digest, reply)).await });
    }

    fn find_link(&mut self, id: &str, cx: &mut Cx<Act>) {
        let Some(session) = self.sessions.iter().find(|one| one.id == id) else { return };
        if !H::LINKS || !session.link.is_empty() || !map::add(&mut self.looking, id) {
            return;
        }
        let (fs, since, id) = (cx.service::<FsV1>(), session.started_ms, id.to_owned());
        cx.run(H::desktop(fs, id.clone(), since), move |desktop| Act::Linked {
            id,
            link: desktop.link,
            parent_id: desktop.parent_id,
            title: desktop.title,
        });
    }

    fn learn(&mut self, id: &str, cx: &mut Cx<Act>) {
        let about = self.sessions.iter().find(|one| one.id == id).map(|one| (one.record.clone(), one.link.clone()));
        let (record, link) = about.unwrap_or_default();
        if !H::KNOWS || record.is_empty() || !map::add(&mut self.learning, id) {
            return;
        }
        let (fs, id) = (cx.service::<FsV1>(), id.to_owned());
        let asked = link.clone();
        let read = async move {
            let mut known = H::known(fs.clone(), record).await;
            let called = if asked.is_empty() { String::new() } else { H::called(fs, asked).await };
            if !called.trim().is_empty() {
                known.title = called;
            }
            known
        };
        cx.run(read, move |known| Act::Known { id, known, link });
    }

    pub(crate) fn ask_helper(&mut self, id: &str, cx: &mut Cx<Act>) {
        if !H::SUBAGENTS {
            return;
        }
        let Some(helper) = self.sessions.iter().find(|one| one.id == id) else { return };
        let ended = helper.ended;
        let record = self.sessions.iter().find(|one| one.id == helper.parent_id).map(|one| one.record.clone()).unwrap_or_default();
        if record.is_empty() || !map::add(&mut self.helping, id) {
            return;
        }
        let (fs, id) = (cx.service::<FsV1>(), id.to_owned());
        cx.run(H::helper(fs, record, id.clone(), ended), move |helper| Act::Helped { id, helper });
    }

    pub(crate) fn look_again(&mut self, quiet: &[String], cx: &mut Cx<Act>) {
        let helpers: Vec<&String> = quiet.iter().filter(|id| self.sessions.iter().any(|one| one.id == **id && sessions::runs_for_another(one))).collect();
        if helpers.len() < quiet.len() {
            self.scan(cx);
        }
        for id in helpers.into_iter().cloned().collect::<Vec<_>>() {
            self.ask_helper(&id, cx);
        }
    }

    fn learned(&mut self, id: &str, known: &Known, link: &str) {
        let Some(session) = self.sessions.iter_mut().find(|one| one.id == id) else { return };
        if !known.title.trim().is_empty() && session.link == link {
            session.title = first_line(&known.title, sessions::TITLE);
        }
        if !known.model.is_empty() {
            let bare = session.facts.first().and_then(|fact| fact.split_once(" · ")).map(|(model, _)| model);
            if bare != Some(known.model.as_str()) {
                session.facts = vec![known.model.clone()];
            }
            session.context_used = known.context_used;
            session.context_window = known.context_window;
            if known.speed > 0 {
                session.speed = known.speed;
            }
        }
    }

    fn told(&mut self, told: Told, cx: &mut Cx<Act>) {
        if borrowed(H::AGENT, &told.body, &told.ancestors) {
            return;
        }
        let body = H::body(&told.body);
        let starting = body.as_ref().is_some_and(|body| body.hook_event_name == "SessionStart");
        let from_env = moved::<H>(&told.env, if starting { "" } else { &self.config_env });
        if from_env != self.config_env {
            self.config_env = from_env;
            self.check(cx);
            self.scan(cx);
        }
        let Some(body) = body else { return };
        let now = cx.now_ms();
        self.heard = true;
        if H::REWRITES_CONFIG && body.hook_event_name == "SessionStart" {
            self.check(cx);
        }
        let target_id = sessions::apply(&mut self.sessions, &body, now, H::LATE_RESULTS, H::SUBAGENTS);
        host::place(&mut self.sessions, &body.session_id, &told.ancestors, &told.env);
        self.tag(&body.session_id, &told.args);
        if target_id != body.session_id && !target_id.is_empty() {
            host::place(&mut self.sessions, &target_id, &told.ancestors, &told.env);
            self.named.retain(|id| self.sessions.iter().any(|one| one.id == *id));
            if sessions::is_unnamed(&self.sessions, &target_id, &body) && (body.hook_event_name == "SubagentStop" || map::add(&mut self.named, &target_id)) {
                self.ask_helper(&target_id, cx);
            }
        }
        if body.agent_id.is_none() && !body.last_assistant_message.trim().is_empty() {
            let its = self.sessions.iter_mut().find(|one| one.id == body.session_id);
            if let Some(session) = its {
                session.reply_end = sessions::ending(&body.last_assistant_message);
            }
        }
        if matches!(body.hook_event_name.as_str(), "SessionStart" | "UserPromptSubmit" | "Stop") {
            self.find_link(&body.session_id, cx);
            self.learn(&body.session_id, cx);
        } else if body.hook_event_name == "PostToolUse" && self.sessions.iter().any(|one| one.id == body.session_id && one.facts.is_empty()) {
            self.learn(&body.session_id, cx);
        }
        if told.arrived_ms != 0 {
            self.settle(&body, told.arrived_ms, cx);
        }
        for card in &self.cards {
            sessions::set(&mut self.sessions, &card.body.session_id, Status::Waiting, now);
        }
    }

    fn settle(&mut self, body: &Body, heard_ms: u64, cx: &mut Cx<Act>) {
        let event = body.hook_event_name.as_str();
        let over = |card: &Card| {
            if card.body.session_id != body.session_id || card.asked.arrived_ms > heard_ms {
                return false;
            }
            match event {
                "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" => {
                    card.body.agent_id == body.agent_id
                        && card.body.tool_name == body.tool_name
                        && (matches!(card.kind, Kind::Question(_) | Kind::Plan) || card.body.tool_input == body.tool_input)
                }
                "Stop" | "Interrupt" | "UserPromptSubmit" | "SessionEnd" => body.agent_id.is_none(),
                "SubagentStop" => body.agent_id.is_some() && card.body.agent_id == body.agent_id,
                _ => false,
            }
        };
        let just_one = matches!(event, "PostToolUse" | "PostToolUseFailure" | "PermissionDenied");
        let mut found = false;
        let (gone, kept): (Vec<Card>, Vec<Card>) = std::mem::take(&mut self.cards).into_iter().partition(|card| {
            let over = !(just_one && found) && over(card);
            found |= over;
            over
        });
        self.cards = kept;
        for card in gone {
            self.respond(card.asked.id, card.asked.digest, Reply::HandBack, cx);
        }
    }

    pub(crate) fn decide(&mut self, id: &str, verdict: Verdict, cx: &mut Cx<Act>) {
        let Some(card) = self.card(id) else { return };
        if card.sending {
            return;
        }
        let Some(respond) = card.respond(verdict) else { return };
        card.sending = true;
        let (relay, id) = (cx.service::<RelayV1>(), id.to_owned());
        cx.run(async move { relay.respond(Caller::default(), respond).await }, move |done| Act::Decided {
            id,
            verdict,
            failure: done.err().map(|failure| failure.code),
        });
    }

    pub(crate) fn decided(&mut self, id: &str, verdict: Verdict, failure: Option<&str>, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        match failure {
            None => {
                let Some(at) = self.cards.iter().position(|card| card.asked.id == id) else { return };
                let session = self.cards.remove(at).body.session_id;
                if verdict != Verdict::HandBack && !self.cards.iter().any(|card| card.body.session_id == session) {
                    sessions::set(&mut self.sessions, &session, Status::Working, now);
                }
            }
            Some(code::CHANGED | code::UNSUPPORTED | code::NOT_USER | code::AWAY) => {
                if let Some(card) = self.card(id) {
                    card.sending = false;
                }
            }
            Some(_) => self.cards.retain(|card| card.asked.id != id),
        }
    }

    fn show(&mut self, cx: &mut Cx<Act>) {
        self.upkeep(cx);
        self.report(cx);
    }
}

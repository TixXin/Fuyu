use fuyu_plugin::sort_few;
use fuyu_contracts_agents::{Session, Status, approvals::Decide, harness::HarnessV1, jump::Landed};
use fuyu_plugin::{
    Closed, Cx, Env, Failure, Node, Plugin, Surface, Texts, Watch,
    api::Caller,
    view::{Banner, Level, Tone, Trail},
};
use fuyu_system_base::timer::{Due, TimerV1, Wait};
use fuyu_system_data::fs::{FsV1, State, Stat, Watch as Follow};
use fuyu_system_legacy::LegacyV1;
use fuyu_system_relay::{Asked, Gone, RelayV1, Reply, Respond, Told, code};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    marker::PhantomData,
};

use crate::{
    approve,
    borrowed::borrowed,
    card::{Card, Kind, Verdict},
    crew::{listen, moved, places},
    files::{CHANGED, Found},
    harness::Harness,
    hook::{Body, first_line, folder_name},
    host,
    jumps::Said,
    old,
    report::Elsewhere,
    scan::{self, Scanned, Stamp, WINDOW_MS},
    seen,
    sessions::{self, Happened},
    upkeep, view,
};

const NOTICE_MS: u64 = 6_000;
const SETTLE_MS: u64 = 2_000;
const SLOTS: [&str; 2] = ["approval", "approval-next"];

/// Where the configuration file and the relay program are.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Place {
    path: String,
    program: String,
}

/// The plugin of one agent: the session list, the approval cards, the notices and the hooks.
#[derive(Default, Serialize, Deserialize)]
#[serde(default, bound = "H: Harness")]
pub struct Desk<H> {
    pub(crate) sessions: Vec<Session>,
    wanted: bool,
    wrote_for: String,
    config_env: String,
    pub(crate) kept: Vec<String>,
    pub(crate) heard: bool,
    folder_taken: bool,
    pub(crate) replies: BTreeMap<String, String>,
    pub(crate) unseen: BTreeSet<String>,
    cleared: BTreeMap<String, u64>,
    #[serde(skip)]
    stamps: BTreeMap<String, Vec<Stamp>>,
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
    banner: Option<Banner>,
    #[serde(skip)]
    showing: String,
    #[serde(skip)]
    slot: usize,
    #[serde(skip)]
    trail: Option<Trail>,
    #[serde(skip)]
    looking: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) alarm: Option<u64>,
    #[serde(skip)]
    pub(crate) sent: Option<Vec<Session>>,
    #[serde(skip)]
    pub(crate) elsewhere: Elsewhere,
    #[serde(skip)]
    pub(crate) watching: Option<Watch>,
    #[serde(skip)]
    pub(crate) front: Option<u64>,
    #[serde(skip)]
    pub(crate) said: Option<Said>,
    #[serde(skip)]
    pub(crate) said_count: u64,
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
    Ready { approve: Option<bool>, then: Box<Act> },
    Approve,
    Kept(Result<(), String>),
    Told(Told),
    Gone(Gone),
    Placed(Result<(String, Place, bool), String>),
    Checked(Found),
    Resume(bool),
    Refresh,
    Install,
    Installed(Result<Vec<String>, String>),
    Uninstall,
    Uninstalled(Result<(), String>),
    Decide { id: String, verdict: Verdict },
    Decided { id: String, verdict: Verdict, failure: Option<String> },
    #[serde(skip)]
    Remote(Decide),
    Pick { id: String, question: usize, option: usize },
    Type { id: String, question: usize },
    Feedback { id: String },
    Clear,
    Trouble(String),
    Taken,
    Listened(bool),
    Holders,
    Linked { id: String, link: String },
    Due(Due),
    Wanted,
    Jump { id: String },
    Jumped { id: String, banner: bool, asked: bool, landed: Option<Landed> },
    SaidGone,
    Front(Option<u64>),
    Looked { front: Option<String>, notice: Option<(String, Happened)> },
    Changed,
    Scan,
    Scanned(Scanned),
}

impl<H: Harness> Plugin for Desk<H> {
    type Act = Act;

    const TEXT: Texts = H::TEXT;

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        view::page(self, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(RelayV1::asked(), (), Act::Asked);
        cx.watch(RelayV1::told(), (), Act::Told);
        cx.watch(RelayV1::gone(), (), Act::Gone);
        cx.watch(RelayV1::holders(), (), |()| Act::Holders);
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(HarnessV1::wanted(), (), |()| Act::Wanted);
        cx.watch(HarnessV1::decide(), (), Act::Remote);
        let relay = cx.service::<RelayV1>();
        let switch = H::APPROVES.then(|| (cx.service::<FsV1>(), cx.service::<LegacyV1>()));
        cx.run(
            async move {
                let approve = match switch {
                    Some((fs, legacy)) => Some(approve::load(&*fs, &*legacy).await),
                    None => None,
                };
                let found = async {
                    listen::<H>(&*relay).await?;
                    relay.pending(Caller::default(), ()).await
                };
                (approve, found.await)
            },
            |(approve, found)| {
                let then = match found {
                    Ok(waiting) => Act::Pending(waiting),
                    Err(failure) if failure.code == code::TAKEN => Act::Taken,
                    Err(failure) => Act::Trouble(failure.to_string()),
                };
                Act::Ready { approve, then: Box::new(then) }
            },
        );
        self.resume = true;
        self.watch_front(cx);
        self.locate(cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.check(cx);
        self.scan(cx);
        self.show(cx);
    }

    fn banner_closed(&mut self, id: &str, why: Closed, cx: &mut Cx<Act>) {
        if matches!(why, Closed::Dismissed | Closed::HandedBack) && self.banner.is_some() && id == SLOTS[self.slot] {
            self.give_back_the_shown(cx);
        }
    }

    fn visible(&mut self, _surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible {
            self.check(cx);
            self.scan(cx);
            self.listen_again(cx);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Asked(asked) => {
                self.taken = false;
                self.heard = true;
                self.asked(asked, cx);
            }
            Act::Pending(waiting) => waiting.into_iter().for_each(|asked| self.asked(asked, cx)),
            Act::Ready { approve, then } => {
                self.approve = approve;
                std::mem::take(&mut self.early).into_iter().for_each(|asked| self.asked(asked, cx));
                self.act(*then, cx);
            }
            Act::Approve => {
                let on: bool = cx.value().unwrap_or_default();
                self.switch(on, cx);
            }
            Act::Kept(done) => {
                if let Err(trouble) = done {
                    self.trouble = trouble;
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
            }
            Act::Placed(Err(trouble)) | Act::Trouble(trouble) => self.trouble = trouble,
            Act::Taken => self.taken = true,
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
            Act::Refresh => self.locate(cx),
            Act::Install => self.install(cx),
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
            Act::Uninstall => self.uninstall(cx),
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
            Act::Decide { id, verdict } => self.decide(&id, verdict, cx),
            Act::Decided { id, verdict, failure } => self.landed(&id, verdict, failure, cx),
            Act::Pick { id, question, option } => self.pick(&id, question, option, cx),
            Act::Remote(decide) => self.remote(decide, cx),
            Act::Type { id, question } => {
                let typed: String = cx.value().unwrap_or_default();
                if let Some(Kind::Question(questions)) = self.card(&id).map(|card| &mut card.kind)
                    && let Some(one) = questions.get_mut(question)
                {
                    one.typed = typed;
                }
            }
            Act::Feedback { id } => {
                let feedback: String = cx.value().unwrap_or_default();
                if let Some(card) = self.card(&id) {
                    card.feedback = feedback;
                }
            }
            Act::Clear => self.clear(cx),
            Act::Linked { id, link } => {
                self.looking.remove(&id);
                if !link.is_empty()
                    && let Some(session) = self.sessions.iter_mut().find(|one| one.id == id)
                {
                    session.link = link;
                }
            }
            Act::Due(due) => {
                if due.id == upkeep::ALARM {
                    self.alarm = None;
                }
            }
            Act::Wanted => self.sent = None,
            Act::Jump { id } => self.jump(&id, true, cx),
            Act::Jumped { id, banner, asked, landed } => self.jumped(&id, banner, asked, landed, cx),
            Act::SaidGone => self.said = None,
            Act::Front(window) => self.front_changed(window, cx),
            Act::Looked { front, notice } => self.looked(front, notice, cx),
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
        self.follow(scanned.present.then(|| format!("{}/{}", scanned.folder, H::RECORDS)), cx);
        self.stamps = scanned.stamps;
        let now = cx.now_ms();
        scan::merge(&mut self.sessions, &mut self.replies, &self.cleared, scanned.found, now);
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
            let follow = Follow { path: path.clone(), recursive: true };
            self.followed = Some((cx.watch(FsV1::changed(), follow, |_| Act::Changed), path));
        }
    }

    fn changed(&mut self, cx: &mut Cx<Act>) {
        if std::mem::replace(&mut self.scan_soon, true) {
            return;
        }
        let timer = cx.service::<TimerV1>();
        cx.run(async move { timer.wait(Caller::default(), Wait { millis: SETTLE_MS }).await.is_ok() }, |_| Act::Scan);
    }

    fn clear(&mut self, cx: &mut Cx<Act>) {
        if !H::RECORDS.is_empty() {
            let now = cx.now_ms();
            self.cleared.retain(|_, at| now.saturating_sub(*at) < WINDOW_MS);
            let ended = self.sessions.iter().filter(|one| one.ended);
            self.cleared.extend(ended.map(|one| (one.id.clone(), now)));
        }
        self.sessions.retain(|one| !one.ended);
    }

    fn check(&mut self, cx: &mut Cx<Act>) {
        if self.home.is_empty() || self.place.program.is_empty() {
            return;
        }
        self.place.path = self.path(cx);
        let (fs, path, program) = (cx.service::<FsV1>(), self.place.path.clone(), self.place.program.clone());
        cx.run(H::check(fs, cx.service::<RelayV1>(), path, program), Act::Checked);
    }

    fn resume_where_the_folder_is(&mut self, cx: &mut Cx<Act>) {
        let fs = cx.service::<FsV1>();
        let folder = self.place.path.rsplit_once('/').map_or_else(String::new, |(folder, _)| folder.to_owned());
        cx.run(
            async move {
                let found = fs.stat(Caller::default(), Stat { paths: vec![folder] }).await;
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
        let work = H::install(fs, relay, self.place.path.clone(), self.place.program.clone());
        cx.run(work, Act::Installed);
    }

    fn uninstall(&mut self, cx: &mut Cx<Act>) {
        if self.busy || self.place.path.is_empty() {
            return;
        }
        self.busy = true;
        self.wanted = false;
        let fs = cx.service::<FsV1>();
        let work = H::uninstall(fs, self.place.path.clone(), self.place.program.clone(), self.kept.clone());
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
        card.reason = H::SHOWS_REASON;
        card.own = H::OWN_ANSWERS;
        card.name = H::name(card.asked.args.first().map_or("", String::as_str));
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
        self.unseen.insert(card.body.session_id.clone());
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
        let fs = cx.service::<FsV1>();
        cx.run(async move { approve::keep(&*fs, on).await }, Act::Kept);
    }

    fn tag(&mut self, session: &str, args: &[String]) {
        let Some(agent) = args.first().filter(|agent| H::AGENTS.contains(&agent.as_str())) else { return };
        if let Some(one) = self.sessions.iter_mut().find(|one| one.id == session) {
            one.agent.clone_from(agent);
        }
    }

    fn respond(&mut self, id: String, digest: String, reply: Reply, cx: &mut Cx<Act>) {
        let relay = cx.service::<RelayV1>();
        cx.send(async move { relay.respond(Caller::default(), Respond { id, digest, reply }).await });
    }

    fn find_link(&mut self, id: &str, cx: &mut Cx<Act>) {
        let Some(session) = self.sessions.iter().find(|one| one.id == id) else { return };
        if !H::LINKS || !session.link.is_empty() || !self.looking.insert(id.to_owned()) {
            return;
        }
        let (fs, since, id) = (cx.service::<FsV1>(), session.started_ms, id.to_owned());
        cx.run(H::link(fs, id.clone(), since), move |link| Act::Linked { id, link });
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
        let happened = sessions::apply(&mut self.sessions, &body, now, H::LATE_RESULTS);
        host::place(&mut self.sessions, &body.session_id, &told.ancestors, &told.env);
        self.tag(&body.session_id, &told.args);
        if body.agent_id.is_none() && !body.last_assistant_message.trim().is_empty() {
            self.replies.insert(body.session_id.clone(), seen::ending(&body.last_assistant_message));
        }
        if matches!(body.hook_event_name.as_str(), "SessionStart" | "UserPromptSubmit" | "Stop") {
            self.find_link(&body.session_id, cx);
        }
        if told.arrived_ms != 0 {
            self.settle(&body, told.arrived_ms, cx);
        }
        for card in &self.cards {
            sessions::set(&mut self.sessions, &card.body.session_id, Status::Waiting, now);
        }
        if told.arrived_ms != 0 {
            if happened != Happened::Nothing {
                self.unseen.insert(body.session_id.clone());
            }
            self.notify(happened, &body.session_id, cx);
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
        let session = card.body.session_id.clone();
        self.saw(&session, cx);
        if verdict == Verdict::HandBack {
            self.jump(&session, false, cx);
        }
        let (relay, id) = (cx.service::<RelayV1>(), id.to_owned());
        cx.run(async move { relay.respond(Caller::default(), respond).await }, move |done| Act::Decided {
            id,
            verdict,
            failure: done.err().map(|failure| failure.code),
        });
    }

    pub(crate) fn decided(&mut self, id: &str, verdict: Verdict, failure: Option<String>, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        match failure.as_deref() {
            None => {
                self.trouble.clear();
                let Some(at) = self.cards.iter().position(|card| card.asked.id == id) else { return };
                let card = self.cards.remove(at);
                let session = card.body.session_id;
                if verdict != Verdict::HandBack && !self.cards.iter().any(|card| card.body.session_id == session) {
                    sessions::set(&mut self.sessions, &session, Status::Working, now);
                }
            }
            Some(refused @ (code::CHANGED | code::UNSUPPORTED | code::NOT_USER)) => {
                let words = if refused == code::NOT_USER { "card.notUser" } else { "card.refused" };
                self.trouble = cx.t(words).to_owned();
                if let Some(card) = self.card(id) {
                    card.sending = false;
                }
            }
            Some(code::AWAY) => {
                self.trouble = cx.t("card.away").to_owned();
                if let Some(card) = self.card(id) {
                    card.sending = false;
                }
            }
            Some(_) => {
                self.trouble = cx.t("card.expired").to_owned();
                self.cards.retain(|card| card.asked.id != id);
            }
        }
    }

    fn pick(&mut self, id: &str, question: usize, option: usize, cx: &mut Cx<Act>) {
        if self.card(id).is_some_and(|card| card.pick(question, option)) {
            self.decide(id, Verdict::Answers, cx);
        }
    }

    fn notify(&mut self, happened: Happened, session: &str, cx: &mut Cx<Act>) {
        let setting = match happened {
            Happened::Nothing => return,
            Happened::Done | Happened::Failed => "doneNotice",
            Happened::Waiting => "waitingNotice",
        };
        if cx.setting::<bool>(setting) && !self.cards.iter().any(|card| card.body.session_id == session) {
            self.look(Some((session.to_owned(), happened)), cx);
        }
    }

    pub(crate) fn notice(&self, happened: Happened, session: &str, env: &Env) -> Option<Banner> {
        let (key, tone) = match happened {
            Happened::Nothing => return None,
            Happened::Done => ("notice.done", Tone::Good),
            Happened::Failed => ("notice.failed", Tone::Danger),
            Happened::Waiting => ("notice.waiting", Tone::Warn),
        };
        let session = self.sessions.iter().find(|one| one.id == session)?;
        let body = if session.title.is_empty() { folder_name(&session.folder).to_owned() } else { session.title.clone() };
        Some(Banner {
            title: env.tf(key, &[("name", &H::name(&session.agent))]),
            body,
            icon: fuyu_plugin::view::icon("terminal").source.into(),
            tone,
            level: Level::Active,
            ttl_ms: NOTICE_MS,
            ..Banner::default()
        })
    }

    fn give_back_the_shown(&mut self, cx: &mut Cx<Act>) {
        self.banner = None;
        if let Some(at) = self.cards.iter().position(|card| card.asked.id == self.showing) {
            let card = self.cards.remove(at);
            self.respond(card.asked.id, card.asked.digest, Reply::HandBack, cx);
        }
        self.show(cx);
    }

    fn show(&mut self, cx: &mut Cx<Act>) {
        self.upkeep(cx);
        self.prune();
        self.watch_front(cx);
        self.report(cx);
        let trail = view::trail(self, cx);
        if trail != self.trail {
            match &trail {
                Some(trail) => cx.trail("status", trail),
                None => cx.hide_trail("status"),
            }
            self.trail = trail;
        }
        let Some((card, banner)) = view::banner(self, cx) else {
            if self.banner.take().is_some() {
                cx.hide_banner(SLOTS[self.slot]);
            }
            return;
        };
        if card != self.showing {
            if !self.showing.is_empty() {
                if self.banner.take().is_some() {
                    cx.hide_banner(SLOTS[self.slot]);
                }
                self.slot = 1 - self.slot;
            }
            self.showing = card;
        }
        if self.banner.as_ref() != Some(&banner) {
            cx.banner(SLOTS[self.slot], &banner);
            self.banner = Some(banner);
        }
    }
}

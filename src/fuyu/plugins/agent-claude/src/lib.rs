mod card;
mod detail;
mod files;
mod hook;
mod json;
mod sessions;
mod setup;
mod view;

use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::{
    Cx, Env, Failure, Node, Plugin, Surface, Texts,
    api::Caller,
    view::{Banner, Level, Tone, Trail},
};
use fuyu_system_data::fs::FsV1;
use fuyu_system_relay::{Asked, Gone, Listen, RelayV1, Reply, Respond, Told, code};
use serde::{Deserialize, Serialize};

use crate::{
    card::{Card, Kind, Verdict},
    hook::{Body, first_line, folder_name},
    sessions::Happened,
    setup::{Found, Replaced},
};

pub use crate::setup::HOOKS;

const AGENT: &str = "claudeCode";
const NOTICE_MS: u64 = 6_000;
const SLOTS: [&str; 2] = ["approval", "approval-next"];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Place {
    path: String,
    program: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Claude {
    sessions: Vec<Session>,
    replaced: Vec<Replaced>,
    config_env: String,
    #[serde(skip)]
    cards: Vec<Card>,
    #[serde(skip)]
    hooks: Found,
    #[serde(skip)]
    home: String,
    #[serde(skip)]
    place: Place,
    #[serde(skip)]
    busy: bool,
    #[serde(skip)]
    trouble: String,
    #[serde(skip)]
    taken: bool,
    #[serde(skip)]
    banner: Option<Banner>,
    #[serde(skip)]
    showing: String,
    #[serde(skip)]
    slot: usize,
    #[serde(skip)]
    trail: Option<Trail>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Asked(Asked),
    Pending(Vec<Asked>),
    Told(Told),
    Gone(Gone),
    Placed(Result<(String, Place), String>),
    Checked(Found),
    Refresh,
    Install,
    Installed(Result<Vec<Replaced>, String>),
    Uninstall,
    Uninstalled(Result<(), String>),
    Decide { id: String, verdict: Verdict },
    Decided { id: String, verdict: Verdict, failure: Option<String> },
    Pick { id: String, question: usize, option: usize },
    Type { id: String, question: usize },
    Feedback { id: String },
    Clear,
    Trouble(String),
    Taken,
}

impl Plugin for Claude {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        view::page(self, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(RelayV1::asked(), (), Act::Asked);
        cx.watch(RelayV1::told(), (), Act::Told);
        cx.watch(RelayV1::gone(), (), Act::Gone);
        let relay = cx.service::<RelayV1>();
        cx.run(
            async move {
                let listen = Listen {
                    channels: ["approval", "ask", "status"].map(str::to_owned).to_vec(),
                    agent: AGENT.to_owned(),
                };
                relay.listen(Caller::default(), listen).await?;
                relay.pending(Caller::default(), ()).await
            },
            |found| match found {
                Ok(waiting) => Act::Pending(waiting),
                Err(failure) if failure.code == code::TAKEN => Act::Taken,
                Err(failure) => Act::Trouble(failure.to_string()),
            },
        );
        self.locate(cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.check(cx);
        self.show(cx);
    }

    fn visible(&mut self, _surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible {
            self.check(cx);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Asked(asked) => self.asked(asked, cx),
            Act::Pending(waiting) => waiting.into_iter().for_each(|asked| self.asked(asked, cx)),
            Act::Told(told) => self.told(told, cx),
            Act::Gone(gone) => self.cards.retain(|card| card.asked.id != gone.id),
            Act::Placed(Ok((home, place))) => {
                self.home = home;
                self.place = place;
                self.check(cx);
            }
            Act::Placed(Err(trouble)) | Act::Trouble(trouble) => self.trouble = trouble,
            Act::Taken => self.taken = true,
            Act::Checked(found) => self.hooks = found,
            Act::Refresh => self.locate(cx),
            Act::Install => self.install(cx),
            Act::Installed(done) => {
                self.busy = false;
                match done {
                    Ok(replaced) => {
                        self.trouble.clear();
                        for one in replaced {
                            if !self.replaced.contains(&one) {
                                self.replaced.push(one);
                            }
                        }
                    }
                    Err(trouble) => self.trouble = cx.tf("hooks.failed", &[("reason", &trouble)]),
                }
                self.check(cx);
            }
            Act::Uninstall => self.uninstall(cx),
            Act::Uninstalled(done) => {
                self.busy = false;
                match done {
                    Ok(()) => {
                        self.trouble.clear();
                        self.replaced.clear();
                    }
                    Err(trouble) => self.trouble = cx.tf("hooks.failed", &[("reason", &trouble)]),
                }
                self.check(cx);
            }
            Act::Decide { id, verdict } => self.decide(&id, verdict, cx),
            Act::Decided { id, verdict, failure } => self.decided(&id, verdict, failure, cx),
            Act::Pick { id, question, option } => self.pick(&id, question, option, cx),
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
            Act::Clear => self.sessions.retain(|one| !one.ended),
        }
        self.show(cx);
    }
}

impl Claude {
    fn card(&mut self, id: &str) -> Option<&mut Card> {
        self.cards.iter_mut().find(|card| card.asked.id == id)
    }

    fn path(&self, env: &Env) -> String {
        let configured: String = env.setting("configDir");
        files::settings_path(&configured, &self.config_env, &self.home)
    }

    fn locate(&mut self, cx: &mut Cx<Act>) {
        let (relay, fs) = (cx.service::<RelayV1>(), cx.service::<FsV1>());
        cx.run(
            async move {
                let dirs = fs.known_dirs(Caller::default(), ()).await?;
                let program = relay.program(Caller::default(), ()).await?;
                let home = dirs.home.unwrap_or_default();
                Ok::<_, Failure>((home, Place { path: String::new(), program: program.path }))
            },
            |found| Act::Placed(found.map_err(|failure| failure.to_string())),
        );
    }

    fn check(&mut self, cx: &mut Cx<Act>) {
        if self.home.is_empty() || self.place.program.is_empty() {
            return;
        }
        self.place.path = self.path(cx);
        let (fs, path, program) = (cx.service::<FsV1>(), self.place.path.clone(), self.place.program.clone());
        cx.run(files::check(fs, path, program), Act::Checked);
    }

    fn install(&mut self, cx: &mut Cx<Act>) {
        if self.busy || self.place.path.is_empty() {
            return;
        }
        self.busy = true;
        let (fs, relay) = (cx.service::<FsV1>(), cx.service::<RelayV1>());
        let work = files::install(fs, relay, self.place.path.clone(), self.place.program.clone());
        cx.run(work, Act::Installed);
    }

    fn uninstall(&mut self, cx: &mut Cx<Act>) {
        if self.busy || self.place.path.is_empty() {
            return;
        }
        self.busy = true;
        let fs = cx.service::<FsV1>();
        let work = files::uninstall(fs, self.place.path.clone(), self.place.program.clone(), self.replaced.clone());
        cx.run(work, Act::Uninstalled);
    }

    fn asked(&mut self, asked: Asked, cx: &mut Cx<Act>) {
        if self.card(&asked.id).is_some() {
            return;
        }
        let Some(card) = Card::read(asked.clone()) else {
            self.respond(asked.id, asked.digest, Reply::HandBack, cx);
            return;
        };
        let now = cx.now_ms();
        sessions::set(&mut self.sessions, &card.body.session_id, Status::Waiting, now);
        if let Some(session) = self.sessions.iter_mut().find(|one| one.id == card.body.session_id) {
            session.ended = false;
            session.detail = first_line(&format!("{} {}", card.body.tool_name, card.text()), 100);
            if !card.body.cwd.is_empty() {
                session.folder.clone_from(&card.body.cwd);
            }
        }
        self.cards.push(card);
        self.cards.sort_by(|a, b| (a.asked.arrived_ms, &a.asked.id).cmp(&(b.asked.arrived_ms, &b.asked.id)));
    }

    fn respond(&mut self, id: String, digest: String, reply: Reply, cx: &mut Cx<Act>) {
        let relay = cx.service::<RelayV1>();
        cx.send(async move { relay.respond(Caller::default(), Respond { id, digest, reply }).await });
    }

    fn told(&mut self, told: Told, cx: &mut Cx<Act>) {
        if let Some(folder) = told.env.get("CLAUDE_CONFIG_DIR").filter(|folder| !folder.is_empty())
            && *folder != self.config_env
        {
            self.config_env.clone_from(folder);
            self.check(cx);
        }
        let Some(body) = Body::read(&told.body) else { return };
        let now = cx.now_ms();
        let happened = sessions::apply(&mut self.sessions, &body, now);
        self.settle(&body, cx);
        for card in &self.cards {
            sessions::set(&mut self.sessions, &card.body.session_id, Status::Waiting, now);
        }
        if told.arrived_ms != 0 {
            self.notify(happened, &body.session_id, cx);
        }
    }

    fn settle(&mut self, body: &Body, cx: &mut Cx<Act>) {
        let event = body.hook_event_name.as_str();
        let over = |card: &Card| {
            if card.body.session_id != body.session_id {
                return false;
            }
            match event {
                "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" => {
                    card.body.agent_id == body.agent_id
                        && card.body.tool_name == body.tool_name
                        && (matches!(card.kind, Kind::Question(_) | Kind::Plan) || card.body.tool_input == body.tool_input)
                }
                "Stop" | "UserPromptSubmit" | "SessionEnd" => body.agent_id.is_none(),
                "SubagentStop" => body.agent_id.is_some() && card.body.agent_id == body.agent_id,
                _ => false,
            }
        };
        let (gone, kept): (Vec<Card>, Vec<Card>) = std::mem::take(&mut self.cards).into_iter().partition(over);
        self.cards = kept;
        for card in gone {
            self.respond(card.asked.id, card.asked.digest, Reply::HandBack, cx);
        }
    }

    fn decide(&mut self, id: &str, verdict: Verdict, cx: &mut Cx<Act>) {
        let Some(card) = self.card(id) else { return };
        if card.sending {
            return;
        }
        let reply = match verdict {
            Verdict::Allow => Reply::Allow,
            Verdict::Deny => Reply::Deny(Some(card.feedback.trim().to_owned()).filter(|reason| !reason.is_empty())),
            Verdict::HandBack => Reply::HandBack,
            Verdict::Always | Verdict::AcceptEdits | Verdict::Answers => match card.answer(verdict) {
                Some(answer) => Reply::Answer(answer),
                None => return,
            },
        };
        card.sending = true;
        let respond = Respond { id: id.to_owned(), digest: card.asked.digest.clone(), reply };
        let (relay, id) = (cx.service::<RelayV1>(), id.to_owned());
        cx.run(async move { relay.respond(Caller::default(), respond).await }, move |done| Act::Decided {
            id,
            verdict,
            failure: done.err().map(|failure| failure.code),
        });
    }

    fn decided(&mut self, id: &str, verdict: Verdict, failure: Option<String>, cx: &mut Cx<Act>) {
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
            Some(_) => {
                self.trouble = cx.t("card.expired").to_owned();
                self.cards.retain(|card| card.asked.id != id);
            }
        }
    }

    fn pick(&mut self, id: &str, question: usize, option: usize, cx: &mut Cx<Act>) {
        let Some(card) = self.card(id) else { return };
        let Kind::Question(questions) = &mut card.kind else { return };
        let alone = questions.len() == 1;
        let Some(one) = questions.get_mut(question) else { return };
        one.typed.clear();
        if !one.multi {
            one.picked = vec![option];
        } else if let Some(at) = one.picked.iter().position(|picked| *picked == option) {
            one.picked.remove(at);
        } else {
            one.picked.push(option);
            one.picked.sort_unstable();
        }
        if alone && !one.multi {
            self.decide(id, Verdict::Answers, cx);
        }
    }

    fn notify(&mut self, happened: Happened, session: &str, cx: &mut Cx<Act>) {
        let (key, setting, tone) = match happened {
            Happened::Nothing => return,
            Happened::Done => ("notice.done", "doneNotice", Tone::Good),
            Happened::Failed => ("notice.failed", "doneNotice", Tone::Danger),
            Happened::Waiting => ("notice.waiting", "waitingNotice", Tone::Warn),
        };
        if !cx.setting::<bool>(setting) || self.cards.iter().any(|card| card.body.session_id == session) {
            return;
        }
        let Some(session) = self.sessions.iter().find(|one| one.id == session) else { return };
        let body = if session.title.is_empty() { folder_name(&session.folder).to_owned() } else { session.title.clone() };
        let banner = Banner {
            title: cx.t(key).to_owned(),
            body,
            icon: fuyu_plugin::view::icon("terminal").source.into(),
            tone,
            level: Level::Active,
            ttl_ms: NOTICE_MS,
            ..Banner::default()
        };
        cx.banner("notice", &banner);
    }

    fn show(&mut self, cx: &mut Cx<Act>) {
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

fuyu_plugin::export!(Claude);

pub mod address;
pub mod approve;
pub mod asking;
pub mod book;
pub mod calls;
pub mod config;
pub mod feeds;
pub mod gate;
pub mod hello;
pub mod map;
pub mod old;
pub mod pair_code;
pub mod pairing;
pub mod phone;
pub mod qr;
pub mod relay;
pub mod rooms;
pub mod rpc;
pub mod service;
pub mod services;
pub mod state;
pub mod told;
pub mod view;
pub mod wire;

use fuyu_contracts_agents::approvals::{self, Approval, Grant};
use fuyu_contracts_agents::control::Outcome;
use fuyu_contracts_agents::transcript::Page;
use fuyu_contracts_agents::{Session, keep_awake};
use fuyu_contracts_planner::todos::Changed;
use fuyu_plugin::api::{Caller, Failure};
use fuyu_plugin::{Closed, Cx, Env, Node, Plugin, Surface, Texts};
use fuyu_system_base::timer::Due;
use fuyu_system_image::image::Made;
use fuyu_system_machine::crypto::Pair;
use fuyu_system_machine::secrets::{Secret, SecretsV1};
use fuyu_system_net::lan;
use fuyu_system_net::links::{Happened, Listening};
use serde::{Deserialize, Serialize};

use crate::asking::{PAIR_BANNER, Stage};
use crate::book::Book;
use crate::config::Config;
use crate::gate::{Reason, close};
use crate::hello::{Hello, HelloError, Keys};
use crate::old::{Found, tidy};
use crate::rooms::{Room, Rooms};
use crate::rpc::Reply;
use crate::services::LinksV1;
use crate::state::{Live, Peer, Run, Trouble};
use crate::wire::Envelope;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MobileBridge {
    book: Book,
    rooms: Rooms,
    imported: bool,
    skip_old_book: bool,
    old_tidied: bool,
    turn_due: bool,
    known_port: Option<u16>,
    #[serde(skip)]
    config: Config,
    #[serde(skip)]
    live: Live,
    #[serde(skip)]
    run: Run,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Form,
    Pair,
    CancelPair,
    CopyCode,
    Revoke(String),
    AnswerPair {
        no: u64,
        allow: bool,
    },
    #[serde(skip)]
    Happened(Happened),
    #[serde(skip)]
    Here(lan::Here),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Listed(Result<Vec<u64>, Failure>),
    #[serde(skip)]
    OldTidied(bool),
    #[serde(skip)]
    OldFetched(Result<Found, Trouble>),
    Retry,
    #[serde(skip)]
    IdentityLoaded(Result<Option<Pair>, Failure>),
    #[serde(skip)]
    AccessCodeRead(Result<Secret, Failure>),
    #[serde(skip)]
    AccessCodeSaved(bool),
    #[serde(skip)]
    Listening {
        wanted: u16,
        tried: usize,
        done: Result<Listening, Failure>,
    },
    #[serde(skip)]
    HelloRead {
        link: u64,
        device: String,
        read: Result<Hello, HelloError>,
    },
    #[serde(skip)]
    Denied {
        link: u64,
        device: String,
        reason: Reason,
        done: Result<Envelope, Failure>,
    },
    #[serde(skip)]
    Greeted {
        link: u64,
        hello: Hello,
        asking: Option<u64>,
        done: Result<(Envelope, Keys), Failure>,
    },
    #[serde(skip)]
    Opened {
        peer: Peer,
        plain: Option<(u64, Vec<u8>)>,
    },
    #[serde(skip)]
    ProofDue(u64),
    #[serde(skip)]
    Given {
        no: u64,
        done: Result<bool, Failure>,
    },
    #[serde(skip)]
    AskingDue {
        no: u64,
        stage: Stage,
    },
    #[serde(skip)]
    JoinMade {
        link: u64,
        made: Result<String, Failure>,
    },
    #[serde(skip)]
    RoomMade(Result<Room, Failure>),
    #[serde(skip)]
    Drained(String),
    #[serde(skip)]
    PairRoomMade {
        no: u64,
        made: Result<Pair, Failure>,
    },
    #[serde(skip)]
    PairRoomReady(u64),
    #[serde(skip)]
    Drawn {
        no: u64,
        made: Result<Made, Failure>,
    },
    #[serde(skip)]
    CodeOver(u64),
    #[serde(skip)]
    Copied {
        no: u64,
        done: bool,
    },
    #[serde(skip)]
    Reply {
        no: u64,
        id: i64,
        reply: Reply,
    },
    #[serde(skip)]
    PromptSent {
        no: u64,
        id: i64,
        key: Option<String>,
        done: Result<Outcome, Failure>,
    },
    #[serde(skip)]
    ApprovalsListed {
        no: u64,
        id: i64,
        listed: Result<Vec<(u64, Approval)>, Failure>,
        grant: Grant,
    },
    #[serde(skip)]
    Sessions(Vec<Session>),
    #[serde(skip)]
    Arrived(Approval),
    #[serde(skip)]
    PhonesTold {
        phones: Vec<fuyu_system_relay::Phone>,
        done: Result<(), Failure>,
    },
    #[serde(skip)]
    ArrivedWith {
        one: Approval,
        number: Result<u64, Failure>,
        grant: Grant,
    },
    #[serde(skip)]
    ApprovalClosed(approvals::Closed),
    #[serde(skip)]
    Todos(Changed),
    #[serde(skip)]
    Awake(keep_awake::Status),
    #[serde(skip)]
    Locked(bool),
    #[serde(skip)]
    ReadOn {
        key: (String, String),
        page: Result<Page, Failure>,
    },
}

impl MobileBridge {
    pub fn book_id(&self) -> &str {
        &self.book.desktop_id
    }

    pub fn shown_code(&self) -> Option<&str> {
        self.run.shown.as_ref().map(|shown| shown.code.as_str())
    }

    fn reopen(&mut self, cx: &mut Cx<Act>) {
        let pairing: Vec<(u64, u64)> = self.live.talks.iter().filter(|talk| talk.pairing).map(|talk| (talk.no, talk.link)).collect();
        for (no, link) in pairing {
            self.drop_talk(no, cx);
            close(cx, link, 4403, "rejected");
        }
        let links = cx.service::<LinksV1>();
        cx.run(async move { links.list(Caller::default(), ()).await }, Act::Listed);
    }

    fn form(&mut self, cx: &mut Cx<Act>) {
        match cx.row().map(str::to_owned).as_deref() {
            Some("access") => {
                let said: String = cx.value().unwrap_or_default();
                self.set_access_code(&said, cx);
            }
            Some("clearAccess") => self.set_access_code("", cx),
            _ => {}
        }
    }
}

impl Plugin for MobileBridge {
    type Act = Act;
    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        view::page(self, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.config = Config::read(cx, "");
        if self.imported && !self.old_tidied {
            cx.run(tidy(cx.service::<SecretsV1>()), Act::OldTidied);
        }
        if self.config.enabled {
            self.reopen(cx);
        }
        self.refresh(cx);
        self.tidy_pair_room(cx);
        self.sync_held(cx);
        self.sync_phones(cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.refresh(cx);
        self.sync_held(cx);
    }

    fn banner_closed(&mut self, id: &str, why: Closed, cx: &mut Cx<Act>) {
        if id == PAIR_BANNER {
            self.pair_banner_closed(why, cx);
            self.sync_port(cx);
            self.sync_held(cx);
        }
    }

    fn in_memory(&self) -> Option<serde_json::Value> {
        serde_json::to_string(&self.live).ok().map(serde_json::Value::String)
    }

    fn bring_back(&mut self, kept: serde_json::Value) {
        self.live = kept.as_str().and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default();
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Form => self.form(cx),
            Act::Pair => self.start_pairing(cx),
            Act::CancelPair => self.cancel_pairing(cx),
            Act::CopyCode => self.copy_code(cx),
            Act::Revoke(device) => {
                if self.revoke(&device, cx) {
                    self.turn_room(cx);
                }
            }
            Act::AnswerPair { no, allow } => self.answer_pair(no, allow, cx),
            Act::Happened(happened) => self.happened(happened, cx),
            Act::Here(here) => {
                self.run.here = here;
                self.refresh(cx);
            }
            Act::Due(due) => {
                if due.id == service::BEAT {
                    self.beat(cx);
                }
            }
            Act::Listed(open) => {
                if let Ok(open) = open {
                    self.links_left(&open, cx);
                }
            }
            Act::OldTidied(done) => self.old_tidied = done,
            Act::OldFetched(found) => self.old_fetched(found, cx),
            Act::Retry => self.retry(cx),
            Act::IdentityLoaded(loaded) => self.identity_loaded(loaded, cx),
            Act::AccessCodeRead(read) => self.access_code_read(read, cx),
            Act::AccessCodeSaved(saved) => self.access_code_saved(saved, cx),
            Act::Listening { wanted, tried, done } => self.listening(wanted, tried, done, cx),
            Act::HelloRead { link, device, read } => self.hello_read(link, device, read, cx),
            Act::Denied { link, device, reason, done } => self.denied(link, device, reason, done, cx),
            Act::Greeted { link, hello, asking, done } => self.greeted(link, hello, asking, done, cx),
            Act::Opened { peer, plain } => self.opened(&peer, plain, cx),
            Act::ProofDue(no) => self.proof_due(no, cx),
            Act::Given { no, done } => self.given(no, done, cx),
            Act::AskingDue { no, stage } => self.asking_due(no, stage, cx),
            Act::JoinMade { link, made } => self.join_made(link, made, cx),
            Act::RoomMade(made) => self.room_made(made, cx),
            Act::Drained(name) => self.drained(&name, cx),
            Act::PairRoomMade { no, made } => self.pair_room_made(no, made, cx),
            Act::PairRoomReady(no) => self.show_code(no, cx),
            Act::Drawn { no, made } => self.drawn(no, made, cx),
            Act::CodeOver(no) => self.code_over(no, cx),
            Act::Copied { no, done } => self.copied(no, done),
            Act::Reply { no, id, reply } => self.reply(no, id, reply, cx),
            Act::PromptSent { no, id, key, done } => self.prompt_sent(no, id, key, done, cx),
            Act::ApprovalsListed { no, id, listed, grant } => self.approvals_listed(no, id, listed, grant, cx),
            Act::Sessions(sessions) => self.sessions_told(sessions, cx),
            Act::Arrived(one) => self.arrived(one, cx),
            Act::ArrivedWith { one, number, grant } => self.arrived_with(&one, number, grant, cx),
            Act::PhonesTold { phones, done } => self.phones_told(phones, &done),
            Act::ApprovalClosed(closed) => self.approval_closed(&closed, cx),
            Act::Todos(changed) => self.todos_changed(&changed, cx),
            Act::Awake(status) => self.awake_told(status, cx),
            Act::Locked(locked) => self.locked(locked, cx),
            Act::ReadOn { key, page } => self.read(key, page, cx),
        }
        self.sync_port(cx);
        self.sync_held(cx);
        self.sync_phones(cx);
    }
}

fuyu_plugin::export!(MobileBridge);

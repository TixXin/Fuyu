use std::collections::VecDeque;

use fuyu_contracts_agents::keep_awake::Phone;
use fuyu_plugin::Watch;
use fuyu_plugin::api::Failure;
use fuyu_system_net::lan::{Announce, Here};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::hello::{Hello, Keys};
use crate::map::Map;
use crate::pairing::{Limits, Tokens};
use crate::phone::{KeptAwake, PhoneSession};
use crate::rooms::RoomKey;
use crate::told::Told;
use crate::wire::Envelope;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    #[default]
    Lan,
    Tailscale,
    Relay,
}

impl LinkKind {
    pub fn is_shared(self) -> bool {
        self == LinkKind::Relay
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
    pub id: u64,
    pub kind: LinkKind,
    pub from: String,
    pub dial: String,
    pub joined: bool,
    pub greeted: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Talk {
    pub no: u64,
    pub link: u64,
    pub kind: LinkKind,
    pub device: String,
    pub public: String,
    pub name: String,
    pub keys: Keys,
    pub verified: bool,
    pub pairing: bool,
    pub closing: bool,
    pub newcomer: bool,
}

impl Talk {
    pub fn is_unproven(&self) -> bool {
        !self.verified && !self.pairing
    }
}

pub type Peer = (u64, String);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SentOnce {
    pub key: String,
    pub at: u64,
    pub result: Option<Value>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Live {
    pub links: Map<u64, Link>,
    pub talks: Vec<Talk>,
    pub nonces: VecDeque<(String, u64)>,
    pub limits: Limits,
    pub last_talk: u64,
    pub once: VecDeque<SentOnce>,
    pub numbers: VecDeque<Numbered>,
    pub watching: Vec<Watching>,
    pub dials: Map<String, String>,
    pub identity: Option<Identity>,
    pub listen: Option<Listen>,
    pub pair_room: Option<PairRoom>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Numbered {
    pub number: u64,
    pub id: String,
    pub digest: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watching {
    pub device: String,
    pub agent: String,
    pub session: String,
    pub last: Option<u64>,
}

impl Watching {
    pub fn is(&self, key: &(String, String)) -> bool {
        self.agent == key.0 && self.session == key.1
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Listen {
    pub wanted: u16,
    pub port: u16,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Identity {
    pub key: u64,
    pub public: String,
}

pub enum Out {
    Say(Vec<u8>),
    Close(u16, &'static str),
    Unpaired,
}

#[derive(Default)]
pub struct Inbox {
    pub waiting: VecDeque<Envelope>,
    pub opening: bool,
}

#[derive(Default)]
pub struct Lane {
    pub outbox: VecDeque<Out>,
    pub sending: bool,
}

pub struct Asking {
    pub no: u64,
    pub link: u64,
    pub hello: Hello,
    pub sources: Vec<String>,
    pub nonce: String,
    pub code: Option<String>,
    pub approved: bool,
    pub confirm: Option<i64>,
    pub talk: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shown {
    pub no: u64,
    pub code: String,
    pub until: u64,
    pub picture: Option<u64>,
    pub copied: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RelayState {
    #[default]
    Connecting,
    Online,
    Offline,
    Refused,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairRoom {
    pub id: String,
    pub key: u64,
    pub public: Vec<u8>,
}

impl PairRoom {
    pub fn key(&self) -> RoomKey {
        RoomKey::Held { key: self.key, public: self.public.clone() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    PortInUse,
    ListenFailed,
    Keys,
    KeysRefused,
    KeysDamaged,
    BookUnreadable,
    BookDamaged,
}

impl Trouble {
    pub fn with_keys(failure: &Failure) -> Self {
        match failure.code.as_str() {
            "damaged" => Trouble::KeysDamaged,
            "os-permission" | "timeout" => Trouble::KeysRefused,
            _ => Trouble::Keys,
        }
    }

    pub fn refuses(self) -> bool {
        matches!(self, Trouble::BookUnreadable | Trouble::BookDamaged)
    }
}

#[derive(Default)]
pub struct Run {
    pub base: Vec<Watch>,
    pub feeds: Vec<Watch>,
    pub trouble: Option<Trouble>,
    pub port_trouble: Option<Trouble>,
    pub no_address: bool,
    pub importing: bool,
    pub loading: bool,
    pub held: Option<Vec<u64>>,
    pub retrying: bool,
    pub beating: bool,
    pub asked_port: Option<u16>,
    pub access_code: Option<String>,
    pub access_known: bool,
    pub access_code_lost: bool,
    pub access_unread: bool,
    pub here: Here,
    pub announced: Option<Announce>,
    pub told_phone: Phone,
    pub told: Told,
    pub lanes: Map<u64, Lane>,
    pub inboxes: Map<Peer, Inbox>,
    pub greeting: Vec<(u64, String)>,
    pub tokens: Tokens,
    pub asking: Option<Asking>,
    pub last_asking: u64,
    pub shown: Option<Shown>,
    pub pairing: Option<u64>,
    pub pairing_waits: bool,
    pub last_pairing: u64,
    pub making_room: bool,
    pub room_lost: bool,
    pub draining: Vec<String>,
    pub relay: RelayState,
    pub relay_error: String,
    pub sessions: Option<Vec<PhoneSession>>,
    pub awake: Option<KeptAwake>,
    pub reading: Vec<(String, String)>,
    pub read_again: Vec<(String, String)>,
    pub sending: Map<String, Vec<(u64, i64)>>,
}

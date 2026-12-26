use fuyu_plugin::Cx;
use fuyu_plugin::api::{Caller, Failure};
use fuyu_system_base::timer::Wait;
use fuyu_system_machine::secrets::SecretsV1;
use fuyu_system_net::links::{Close, Happened, Hold, Send};
use serde::Serialize;
use serde_json::{Value, json};

use fuyu_plugin::view::{Banner, Tone};

use crate::asking::{OTHER_KEY_BANNER, icon};
use crate::address::{endpoints, is_tailscale, plain_source, wake_targets};
use crate::hello::{Hello, HelloError, Keys, deny, device_of, greet, open, read_hello, seal};
use crate::map::{add, take};
use crate::old::mark_taken;
use crate::pairing::{ANSWER_MS, Endpoints, REVEAL_MS, Relayed, WINDOW_MS, sources};
use crate::rpc::Request;
use crate::services::{Crypto, CryptoV1, Links, LinksV1};
use crate::services::TimerV1;
use crate::state::{Link, LinkKind, Out, Peer, RelayState, Talk};
use crate::wire::{Envelope, is_id, read_json};
use crate::{Act, MobileBridge};

pub const GREETING_MS: u32 = 10_000;
pub const PAIRING_MS: u32 = (REVEAL_MS + WINDOW_MS + ANSWER_MS) as u32;
pub const NONCE_MS: u64 = 20 * 60 * 1000;
pub const MAX_NONCES: usize = 4096;
pub const RECORDS_UNREADABLE: &str = "records-unreadable";

const MAX_WAITING: usize = 1000;
const BATCH: usize = 16;
const MOST_UNPROVEN: usize = 2;
const SEEN_MS: u64 = 60_000;

pub type Reason = &'static str;

pub enum Answer {
    Welcome,
    Ask(u64),
    No(Reason),
}

#[derive(Serialize)]
struct Desktop<'a> {
    id: &'a str,
    name: &'a str,
}

#[derive(Serialize)]
struct Welcome<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    t: Option<&'a str>,
    desktop: Desktop<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    endpoints: Option<Endpoints>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    wake: Vec<crate::address::Wake>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pair: Option<Promise<'a>>,
}

#[derive(Serialize)]
pub struct Promise<'a> {
    pub v: u32,
    pub c: &'a str,
}

impl MobileBridge {
    pub fn happened(&mut self, happened: Happened, cx: &mut Cx<Act>) {
        match happened {
            Happened::Accepted { link, from, .. } => {
                let from = plain_source(&from);
                let kind = if is_tailscale(&from) { LinkKind::Tailscale } else { LinkKind::Lan };
                self.live.links.insert(link, Link { id: link, kind, from, ..Link::default() });
            }
            Happened::Dialed { link, name, .. } => self.dialed(link, name, cx),
            Happened::Message { link, text, .. } => self.message(link, &text, cx),
            Happened::Closed { link, .. } => self.closed(link, cx),
            Happened::Failed { name, .. } => self.dial_failed(&name),
            _ => {}
        }
    }

    pub fn links_left(&mut self, open: &[u64], cx: &mut Cx<Act>) {
        let gone: Vec<u64> = self.live.links.keys().filter(|link| !open.contains(link)).copied().collect();
        for link in gone {
            self.closed(link, cx);
        }
        for link in open.iter().filter(|link| !self.live.links.contains_key(link)) {
            close(cx, *link, 1001, "bridge stopped");
        }
        let unproven: Vec<u64> = self.live.talks.iter().filter(|talk| talk.is_unproven()).map(|talk| talk.no).collect();
        for no in unproven {
            wait_for_proof(no, cx);
        }
    }

    fn message(&mut self, id: u64, text: &str, cx: &mut Cx<Act>) {
        let Some(link) = self.live.links.get(&id) else {
            close(cx, id, 1001, "bridge stopped");
            return;
        };
        let frame = serde_json::from_str::<Value>(text).ok().filter(Value::is_object);
        if link.kind.is_shared() {
            if let Some(frame) = frame {
                self.relayed(id, frame, cx);
            }
            return;
        }
        let Some(frame) = frame else {
            close(cx, id, 4400, "bad json");
            return;
        };
        if !link.joined {
            self.join_direct(id, &frame, cx);
            return;
        }
        match frame["type"].as_str() {
            Some("ping") => send(cx, id, json!({ "type": "pong", "ts": cx.now_ms() }).to_string()),
            Some("cipher") => self.cipher(id, frame, cx),
            _ => {}
        }
    }

    fn join_direct(&mut self, id: u64, frame: &Value, cx: &mut Cx<Act>) {
        let said = |key: &str| frame[key].as_str().filter(|text| is_id(text));
        let wanted = |room: &str| self.refuses() || room == self.book.desktop_id;
        let asked = said("deviceId").zip(said("roomId").filter(|room| wanted(room)));
        let Some((device, room)) = asked.filter(|_| frame["type"] == "join" && frame["role"] == "mobile") else {
            close(cx, id, 4400, "join required");
            return;
        };
        let joined = Joined { kind: "joined", device_id: device, role: "mobile", peers: [Seen { device_id: room, role: "desktop" }] };
        send(cx, id, serde_json::to_string(&joined).unwrap_or_default());
        if let Some(link) = self.live.links.get_mut(&id) {
            link.joined = true;
        }
        hold(cx, id, GREETING_MS, "handshake timeout");
    }

    fn relayed(&mut self, id: u64, frame: Value, cx: &mut Cx<Act>) {
        let joined = self.live.links.get(&id).is_some_and(|link| link.joined);
        match frame["type"].as_str() {
            Some("joined") => self.relay_joined(id, cx),
            Some("cipher") if joined => self.cipher(id, frame, cx),
            Some("peer-left") => {
                if let Some(device) = frame["deviceId"].as_str() {
                    self.peer_left(&(id, device.to_owned()), cx);
                }
            }
            Some("error") if joined && frame["to"].is_string() => {}
            Some("error") => self.relay_refused(id, frame["code"].as_str().unwrap_or("relay error")),
            _ => {}
        }
    }

    fn cipher(&mut self, id: u64, frame: Value, cx: &mut Cx<Act>) {
        let Ok(envelope) = serde_json::from_str::<Envelope>(&frame.to_string()) else { return };
        if envelope.is_hello() {
            self.hello(id, envelope, cx);
            return;
        }
        let shared = self.live.links.get(&id).is_some_and(|link| link.kind.is_shared());
        let from = envelope.from.clone().filter(|_| shared);
        if shared && from.is_none() {
            return;
        }
        let peer = (id, from.unwrap_or_default());
        if self.talks_of(&peer).next().is_none() {
            return;
        }
        let inbox = self.run.inboxes.or_default(peer.clone());
        if inbox.waiting.len() < MAX_WAITING {
            inbox.waiting.push_back(envelope);
        }
        self.take(&peer, cx);
    }

    pub fn talks_of<'a>(&'a self, peer: &'a Peer) -> impl Iterator<Item = &'a Talk> {
        let (link, device) = peer;
        self.live.talks.iter().filter(move |talk| talk.link == *link && (device.is_empty() || talk.device == *device))
    }

    pub fn is_talking_on(&self, link: u64) -> bool {
        self.live.talks.iter().any(|talk| talk.link == link)
    }

    fn peer_left(&mut self, peer: &Peer, cx: &mut Cx<Act>) {
        let gone: Vec<u64> = self.talks_of(peer).map(|talk| talk.no).collect();
        for no in gone {
            self.drop_talk(no, cx);
        }
        if let Some(inbox) = self.run.inboxes.get_mut(peer) {
            inbox.waiting.clear();
        }
    }

    pub fn talk(&self, no: u64) -> Option<&Talk> {
        self.live.talks.iter().find(|talk| talk.no == no)
    }

    pub fn talk_mut(&mut self, no: u64) -> Option<&mut Talk> {
        self.live.talks.iter_mut().find(|talk| talk.no == no)
    }

    fn is_shared(&self, link: u64) -> bool {
        self.live.links.get(&link).is_none_or(|link| link.kind.is_shared())
    }

    pub fn close_direct(&self, link: u64, code: u16, reason: &str, cx: &mut Cx<Act>) {
        if !self.is_shared(link) {
            close(cx, link, code, reason);
        }
    }

    fn hello(&mut self, link: u64, envelope: Envelope, cx: &mut Cx<Act>) {
        let Some(device) = device_of(&envelope) else {
            self.close_direct(link, 4401, HelloError::BadFrame.code(), cx);
            return;
        };
        let Some(identity) = self.live.identity.as_ref().map(|identity| identity.key) else { return };
        if !add(&mut self.run.greeting, (link, device.clone())) {
            return;
        }
        let (crypto, now) = (cx.service::<CryptoV1>(), cx.now_ms());
        cx.run(async move { read_hello(&*crypto, identity, &envelope, now).await }, move |read| Act::HelloRead { link, device, read });
    }

    pub fn hello_read(&mut self, link: u64, device: String, read: Result<Hello, HelloError>, cx: &mut Cx<Act>) {
        let hello = match read {
            Ok(hello) => hello,
            Err(error) => {
                take(&mut self.run.greeting, &(link, device));
                self.close_direct(link, 4401, error.code(), cx);
                if error == HelloError::KeyGone {
                    self.live.identity = None;
                    self.refresh(cx);
                }
                return;
            }
        };
        let identity = self.live.identity.as_ref().map(|one| one.key);
        let Some(identity) = identity.filter(|_| self.live.links.contains_key(&link)) else {
            take(&mut self.run.greeting, &(link, device));
            forget(cx, vec![hello.key()]);
            return;
        };
        let crypto = cx.service::<CryptoV1>();
        let (asking, body) = match self.authorize(&hello, link, cx) {
            Answer::Welcome => (None, self.welcome(None, true)),
            Answer::Ask(no) => {
                let promise = self.promise();
                let promise = promise.as_deref().map(|c| Promise { v: crate::pairing::PAIR_PROTOCOL, c });
                (Some(no), self.welcome(promise, true))
            }
            Answer::No(reason) => {
                cx.run(async move { deny(&*crypto, &hello, reason).await }, move |done| Act::Denied { link, device, reason, done });
                return;
            }
        };
        cx.run(
            async move {
                let done = greet(&*crypto, identity, &hello, body).await;
                (hello, done)
            },
            move |(hello, done)| Act::Greeted { link, hello, asking, done },
        );
    }

    pub fn denied(&mut self, link: u64, device: String, reason: Reason, done: Result<Envelope, Failure>, cx: &mut Cx<Act>) {
        take(&mut self.run.greeting, &(link, device));
        if let Ok(envelope) = done {
            send(cx, link, envelope.text());
        }
        self.close_direct(link, 4403, reason, cx);
    }

    fn authorize(&mut self, hello: &Hello, link: u64, cx: &mut Cx<Act>) -> Answer {
        if self.refuses() {
            return Answer::No(RECORDS_UNREADABLE);
        }
        let now = cx.now_ms();
        self.live.nonces.retain(|(_, until)| *until > now);
        self.live.limits.prune(now);
        if self.has_seen(&hello.nonce) {
            return Answer::No("replayed");
        }
        let paired = self.book.find(&hello.device).map(|device| (device.is(&hello.public), device.name.clone()));
        let known = paired.is_some();
        if let Some(token) = &hello.token {
            if !self.run.tokens.take(token, now) {
                return Answer::No("pairing-expired");
            }
            self.hide_code(cx);
            if let Some((false, name)) = paired {
                other_key(&name, cx);
                return Answer::No("rejected");
            }
            if !known && self.book.is_full() {
                return Answer::No("too-many-devices");
            }
            self.remember_nonce(&hello.nonce, now);
            self.live.limits.forgive(&self.sources(link, &hello.device));
            return Answer::Welcome;
        }
        if !known && hello.asks != crate::hello::Asks::Nothing {
            return self.ask(hello, link, cx);
        }
        if !self.book.knows(&hello.device, &hello.public) {
            return Answer::No("not-paired");
        }
        self.remember_nonce(&hello.nonce, now);
        Answer::Welcome
    }

    pub fn sources(&self, link: u64, device: &str) -> Vec<String> {
        let from = self.live.links.get(&link).map(|link| link.from.as_str()).unwrap_or_default();
        sources(from, device)
    }

    pub fn has_seen(&self, nonce: &str) -> bool {
        self.live.nonces.iter().any(|(seen, _)| seen == nonce)
    }

    pub fn remember_nonce(&mut self, nonce: &str, now: u64) {
        while self.live.nonces.len() >= MAX_NONCES {
            self.live.nonces.pop_front();
        }
        self.live.nonces.push_back((nonce.to_owned(), now + NONCE_MS));
    }

    pub fn add_device(&mut self, hello: &Hello, cx: &mut Cx<Act>) {
        let asking = self.live.talks.iter().find(|talk| talk.device == hello.device && talk.pairing).map(|talk| (talk.no, talk.link));
        if let Some((no, link)) = asking {
            self.drop_talk(no, cx);
            self.close_direct(link, 4403, "replaced", cx);
        }
        self.book.add(hello, cx.now_ms());
    }

    pub fn endpoints(&self) -> Endpoints {
        let mut found = self.live.listen.map(|listen| endpoints(&self.run.here.cards, listen.port)).unwrap_or_default();
        found.relay = self.rooms.active.as_ref().and_then(|room| self.relayed_in(&room.id));
        found
    }

    pub fn relayed_in(&self, room: &str) -> Option<Relayed> {
        let url = self.config.relay.clone()?;
        Some(Relayed { url, room: room.to_owned(), access_code: self.run.access_code.clone() })
    }

    pub fn welcome(&self, pair: Option<Promise>, sealed: bool) -> Vec<u8> {
        let full = pair.is_none();
        let welcome = Welcome {
            t: sealed.then_some("welcome"),
            desktop: Desktop { id: &self.book.desktop_id, name: &self.config.name },
            endpoints: full.then(|| self.endpoints()),
            wake: if full { wake_targets(&self.run.here.cards) } else { Vec::new() },
            pair,
        };
        serde_json::to_vec(&welcome).unwrap_or_default()
    }

    pub fn greeted(&mut self, link: u64, hello: Hello, asking: Option<u64>, done: Result<(Envelope, Keys), Failure>, cx: &mut Cx<Act>) {
        take(&mut self.run.greeting, &(link, hello.device.clone()));
        let still_asking = asking.is_none() || asking == self.run.asking.as_ref().map(|one| one.no);
        let Ok((envelope, keys)) = done else {
            if asking.is_some() && still_asking {
                self.end_asking(false, cx);
            }
            self.close_direct(link, 4401, HelloError::BadHello.code(), cx);
            return;
        };
        let Some(kind) = self.live.links.get(&link).map(|link| link.kind).filter(|_| still_asking) else {
            forget(cx, vec![keys.send, keys.receive]);
            return;
        };
        let newcomer = hello.token.is_some();
        if asking.is_none() && !newcomer && !self.book.knows(&hello.device, &hello.public) {
            forget(cx, vec![keys.send, keys.receive]);
            self.close_direct(link, 4403, "not-paired", cx);
            return;
        }
        let peer = (link, if kind.is_shared() { hello.device.clone() } else { String::new() });
        let asked: Vec<u64> = self.talks_of(&peer).filter(|talk| talk.pairing).map(|talk| talk.no).collect();
        let unproven: Vec<u64> = self.talks_of(&peer).filter(|talk| talk.is_unproven()).map(|talk| talk.no).collect();
        let too_many = (unproven.len() + 1).saturating_sub(MOST_UNPROVEN);
        for before in asked.into_iter().chain(unproven.into_iter().take(too_many)) {
            self.drop_talk(before, cx);
        }
        send(cx, link, envelope.text());
        self.live.last_talk += 1;
        let no = self.live.last_talk;
        self.live.talks.push(Talk {
            no,
            link,
            kind,
            device: hello.device,
            public: hello.public,
            name: hello.name,
            keys,
            pairing: asking.is_some(),
            newcomer,
            ..Talk::default()
        });
        if let Some(asking) = self.run.asking.as_mut().filter(|one| Some(one.no) == asking) {
            asking.talk = Some(no);
        }
        let first = self.live.links.get_mut(&link).is_some_and(|link| !std::mem::replace(&mut link.greeted, true));
        if asking.is_none() {
            wait_for_proof(no, cx);
        }
        if !kind.is_shared() && (asking.is_some() || first) {
            hold(cx, link, if asking.is_some() { PAIRING_MS } else { GREETING_MS }, "handshake timeout");
        }
    }

    pub fn proof_due(&mut self, no: u64, cx: &mut Cx<Act>) {
        if self.talk(no).is_some_and(Talk::is_unproven) {
            self.drop_talk(no, cx);
            self.tidy_pair_room(cx);
        }
    }

    fn take(&mut self, peer: &Peer, cx: &mut Cx<Act>) {
        let mut keys: Vec<(bool, u64, u64)> = self.talks_of(peer).map(|talk| (!talk.verified, talk.no, talk.keys.receive)).collect();
        keys.sort_unstable();
        let Some(inbox) = self.run.inboxes.get_mut(peer).filter(|inbox| !inbox.opening) else { return };
        let Some(envelope) = inbox.waiting.pop_front() else { return };
        inbox.opening = true;
        let (crypto, peer) = (cx.service::<CryptoV1>(), peer.clone());
        let opened = async move {
            for (_, no, key) in keys {
                if let Some(plain) = open(&*crypto, key, &envelope).await {
                    return Some((no, plain));
                }
            }
            None
        };
        cx.run(opened, move |plain| Act::Opened { peer, plain });
    }

    pub fn opened(&mut self, peer: &Peer, plain: Option<(u64, Vec<u8>)>, cx: &mut Cx<Act>) {
        if let Some(inbox) = self.run.inboxes.get_mut(peer) {
            inbox.opening = false;
        }
        if let Some((no, plain)) = plain.filter(|(_, plain)| read_json::<serde::de::IgnoredAny>(plain).is_some()) {
            self.heard(no, &plain, cx);
        }
        self.take(peer, cx);
    }

    fn admit(&mut self, talk: &Talk, cx: &mut Cx<Act>) -> Result<(), Reason> {
        match self.book.find(&talk.device) {
            Some(device) if !device.is(&talk.public) => return Err("rejected"),
            None if self.book.is_full() => return Err("too-many-devices"),
            _ => {}
        }
        let (device, public, name) = (talk.device.clone(), talk.public.clone(), talk.name.clone());
        self.add_device(&Hello { device, public, name, ..Hello::default() }, cx);
        if let Some(talk) = self.talk_mut(talk.no) {
            talk.newcomer = false;
        }
        Ok(())
    }

    fn heard(&mut self, no: u64, plain: &[u8], cx: &mut Cx<Act>) {
        let Some(talk) = self.talk(no).cloned() else { return };
        let request = Request::read(plain);
        if talk.pairing {
            if let Some(request) = request.filter(|_| !talk.closing) {
                self.asked(no, request, cx);
            }
            return;
        }
        let known = self.book.knows(&talk.device, &talk.public);
        let let_in = if talk.newcomer { self.admit(&talk, cx) } else { known.then_some(()).ok_or("not-paired") };
        if let Err(reason) = let_in {
            self.drop_talk(no, cx);
            self.close_direct(talk.link, 4403, reason, cx);
            return;
        }
        let now = cx.now_ms();
        if self.book.find(&talk.device).is_some_and(|device| now.saturating_sub(device.last_seen_at) >= SEEN_MS) {
            self.book.seen(&talk.device, now);
        }
        if !talk.verified {
            self.book.rename(&talk.device, &talk.name, now);
            self.verify(no, cx);
        }
        if let Some(request) = request.filter(|_| !talk.closing) {
            self.call(no, request, cx);
        }
    }

    pub fn verify(&mut self, no: u64, cx: &mut Cx<Act>) {
        let Some(talk) = self.talk(no) else { return };
        let peer = (talk.link, if talk.kind.is_shared() { talk.device.clone() } else { String::new() });
        let before: Vec<u64> = self.talks_of(&peer).map(|talk| talk.no).filter(|before| *before != no).collect();
        for before in before {
            self.drop_talk(before, cx);
        }
        let Some(talk) = self.talk_mut(no) else { return };
        talk.verified = true;
        talk.pairing = false;
        let (link, shared) = (talk.link, talk.kind.is_shared());
        if !shared {
            hold(cx, link, 0, "");
        }
        self.known_port = self.live.listen.map(|listen| listen.port).or(self.known_port);
        self.talks_changed(cx);
    }

    pub fn say(&mut self, no: u64, out: Out, cx: &mut Cx<Act>) {
        let Some((link, shared)) = self.talk(no).map(|talk| (talk.link, talk.kind.is_shared())) else { return };
        let lane = self.run.lanes.or_default(no);
        if lane.outbox.len() >= MAX_WAITING {
            self.drop_talk(no, cx);
            if !shared {
                close(cx, link, 4408, "too slow");
            }
            return;
        }
        lane.outbox.push_back(out);
        self.give(no, cx);
    }

    fn give(&mut self, no: u64, cx: &mut Cx<Act>) {
        let Some(talk) = self.talk(no).cloned() else { return };
        let Some(lane) = self.run.lanes.get_mut(&no).filter(|lane| !lane.sending && !lane.outbox.is_empty()) else { return };
        lane.sending = true;
        let most = lane.outbox.len().min(BATCH);
        let batch: Vec<Out> = lane.outbox.drain(..most).collect();
        let (crypto, links) = (cx.service::<CryptoV1>(), cx.service::<LinksV1>());
        cx.run(async move { pass(&*crypto, &*links, &talk, batch).await }, move |done| Act::Given { no, done });
    }

    pub fn given(&mut self, no: u64, done: Result<bool, Failure>, cx: &mut Cx<Act>) {
        if let Some(lane) = self.run.lanes.get_mut(&no) {
            lane.sending = false;
        }
        match done {
            Ok(true) => self.unpaired(no, cx),
            Ok(false) => self.give(no, cx),
            Err(_) => {
                let link = self.talk(no).map(|talk| talk.link);
                self.drop_talk(no, cx);
                if let Some(link) = link {
                    self.close_direct(link, 1011, "send failed", cx);
                }
            }
        }
    }

    pub fn emit<T: Serialize>(&mut self, name: &str, data: &T, to: impl Fn(&Talk) -> bool, cx: &mut Cx<Act>) {
        let list: Vec<u64> = self.live.talks.iter().filter(|talk| talk.verified && !talk.closing && to(talk)).map(|talk| talk.no).collect();
        if list.is_empty() {
            return;
        }
        let body = crate::rpc::event(name, data);
        for no in list {
            self.say(no, Out::Say(body.clone()), cx);
        }
    }

    pub fn drop_talk(&mut self, no: u64, cx: &mut Cx<Act>) {
        let Some(at) = self.live.talks.iter().position(|talk| talk.no == no) else { return };
        let talk = self.live.talks.remove(at);
        self.run.lanes.remove(&no);
        forget(cx, vec![talk.keys.send, talk.keys.receive]);
        if self.run.asking.as_ref().is_some_and(|asking| asking.talk == Some(no)) {
            self.end_asking(true, cx);
        }
        if talk.verified {
            self.talks_changed(cx);
        }
    }

    pub fn closed(&mut self, id: u64, cx: &mut Cx<Act>) {
        let Some(link) = self.live.links.remove(&id) else { return };
        if self.run.asking.as_ref().is_some_and(|asking| asking.link == id) {
            self.end_asking(true, cx);
        }
        while let Some(no) = self.live.talks.iter().find(|talk| talk.link == id).map(|talk| talk.no) {
            self.drop_talk(no, cx);
        }
        let boxes: Vec<Peer> = self.run.inboxes.keys().filter(|peer| peer.0 == id).cloned().collect();
        for peer in boxes {
            self.run.inboxes.remove(&peer);
        }
        self.run.greeting.retain(|(on, _)| *on != id);
        if link.kind.is_shared() && self.is_active_dial(&link.dial) && self.run.relay != RelayState::Refused {
            self.run.relay = RelayState::Offline;
        }
    }

    pub fn revoke(&mut self, device: &str, cx: &mut Cx<Act>) -> bool {
        let existed = self.book.remove(device);
        if existed && !self.old_tidied {
            cx.send(mark_taken(cx.service::<SecretsV1>()));
        }
        while let Some((no, link)) = self.live.talks.iter().find(|talk| talk.device == device).map(|talk| (talk.no, talk.link)) {
            self.drop_talk(no, cx);
            self.close_direct(link, 4403, "revoked", cx);
        }
        existed
    }

    fn unpaired(&mut self, no: u64, cx: &mut Cx<Act>) {
        let Some(talk) = self.talk(no).filter(|talk| talk.verified) else { return };
        let device = talk.device.clone();
        if self.revoke(&device, cx) {
            self.turn_room(cx);
        }
    }

    pub fn refuses(&self) -> bool {
        self.run.trouble.is_some_and(crate::state::Trouble::refuses)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Joined<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    device_id: &'a str,
    role: &'a str,
    peers: [Seen<'a>; 1],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Seen<'a> {
    device_id: &'a str,
    role: &'a str,
}

async fn pass(crypto: &dyn Crypto, links: &dyn Links, talk: &Talk, batch: Vec<Out>) -> Result<bool, Failure> {
    for out in batch {
        match out {
            Out::Say(body) => {
                let to = talk.kind.is_shared().then(|| talk.device.clone());
                let envelope = seal(crypto, talk.keys.send, body, None, to).await?;
                links.send(Caller::default(), Send::new(talk.link, envelope.text())).await?;
            }
            Out::Close(code, reason) => {
                if !talk.kind.is_shared() {
                    links.close(Caller::default(), Close::new(talk.link, code, reason.to_owned())).await?;
                }
            }
            Out::Unpaired => return Ok(true),
        }
    }
    Ok(false)
}

fn wait_for_proof(no: u64, cx: &mut Cx<Act>) {
    let timer = cx.service::<TimerV1>();
    let wait = Wait::new(u64::from(GREETING_MS));
    cx.run(async move { timer.wait(Caller::default(), wait).await }, move |_| Act::ProofDue(no));
}

fn other_key(name: &str, cx: &mut Cx<Act>) {
    let title = cx.tf("pair.otherKeyTitle", &[("name", &name)]);
    let body = cx.t("pair.otherKeyBody").to_owned();
    let banner = Banner::new().with_title(title).with_body(body).with_icon(icon()).with_tone(Tone::Warn).with_ttl_ms(ANSWER_MS);
    cx.banner(OTHER_KEY_BANNER, &banner);
}

pub fn send(cx: &mut Cx<Act>, link: u64, text: String) {
    let links = cx.service::<LinksV1>();
    cx.send(async move { links.send(Caller::default(), Send::new(link, text)).await });
}

pub fn close(cx: &mut Cx<Act>, link: u64, code: u16, reason: &str) {
    let links = cx.service::<LinksV1>();
    let close = Close::new(link, code, reason.to_owned());
    cx.send(async move { links.close(Caller::default(), close).await });
}

pub fn hold(cx: &mut Cx<Act>, link: u64, for_ms: u32, reason: &str) {
    let links = cx.service::<LinksV1>();
    let hold = Hold::new().with_link(link).with_for_ms(for_ms).with_reason(reason.to_owned());
    cx.send(async move { links.hold(Caller::default(), hold).await });
}

pub fn forget(cx: &mut Cx<Act>, keys: Vec<u64>) {
    let crypto = cx.service::<CryptoV1>();
    cx.send(async move { crypto.forget(Caller::default(), keys).await });
}

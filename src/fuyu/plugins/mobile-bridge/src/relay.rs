use fuyu_plugin::Cx;
use fuyu_plugin::api::{Caller, Failure};
use fuyu_system_base::timer::Wait;
use fuyu_system_machine::secrets::{Remove, SecretsV1};

use crate::gate::{forget, send};
use crate::map::{add, take};
use crate::rooms::{Entering, Room, RoomKey, join, new_room, room_of};
use crate::services::{CryptoV1, LinksV1, TimerV1};
use crate::state::{Link, LinkKind, PairRoom, RelayState};
use crate::wanted::crypto::Pair;
use crate::wanted::links::{Dial, HangUp};
use crate::{Act, MobileBridge};

pub const MAX_FRAME: u32 = 262_144;

const DRAIN_MS: u64 = 200;
const PAIR_READY_MS: u64 = 300;
const PING_MS: u32 = 25_000;

impl MobileBridge {
    pub fn relay_url(&self) -> Option<&str> {
        let ready = self.is_running() && self.run.access_known;
        self.config.relay.as_deref().filter(|_| ready)
    }

    pub fn is_active_dial(&self, name: &str) -> bool {
        self.rooms.active.as_ref().is_some_and(|room| room.id == name)
    }

    fn wanted_rooms(&self) -> Vec<String> {
        if self.relay_url().is_none() {
            return Vec::new();
        }
        let kept = self.rooms.active.iter().chain(self.rooms.retiring.iter().map(|one| &one.room)).map(|room| room.id.clone());
        kept.chain(self.live.pair_room.iter().map(|room| room.id.clone())).collect()
    }

    pub fn sync_dials(&mut self, cx: &mut Cx<Act>) {
        if self.is_running() && !self.run.access_known {
            return;
        }
        let url = self.relay_url().unwrap_or_default().to_owned();
        if !url.is_empty() && (self.rooms.active.is_none() || self.turn_due) {
            self.make_room(cx);
        }
        let wanted = self.wanted_rooms();
        let held: Vec<(String, String)> = self.live.dials.entries().to_vec();
        for (name, before) in held {
            if !wanted.contains(&name) && !url.is_empty() && before == url && self.is_talking_in(&name) {
                self.drain(name, cx);
            } else if !wanted.contains(&name) || before != url {
                self.hang_up(&name, cx);
            }
        }
        for name in wanted {
            if self.live.dials.contains_key(&name) {
                continue;
            }
            self.live.dials.insert(name.clone(), url.clone());
            if self.is_active_dial(&name) {
                self.run.relay = RelayState::Connecting;
                self.run.relay_error.clear();
            }
            let links = cx.service::<LinksV1>();
            let dial = Dial { name, url: url.clone(), max_bytes: MAX_FRAME, ping: ping(cx.now_ms()), ping_ms: PING_MS };
            cx.send(async move { links.dial(Caller::default(), dial).await });
        }
    }

    pub fn redial(&mut self, cx: &mut Cx<Act>) {
        self.hang_up_all(cx);
        self.sync_dials(cx);
    }

    pub fn hang_up_all(&mut self, cx: &mut Cx<Act>) {
        let names: Vec<String> = self.live.dials.keys().cloned().collect();
        for name in names {
            self.hang_up(&name, cx);
        }
    }

    fn link_of(&self, dial: &str) -> Option<u64> {
        self.live.links.values().find(|link| link.kind.is_shared() && link.dial == dial).map(|link| link.id)
    }

    fn is_talking_in(&self, dial: &str) -> bool {
        self.link_of(dial).is_some_and(|link| self.talk_on(link, None).is_some())
    }

    fn drain(&mut self, name: String, cx: &mut Cx<Act>) {
        if add(&mut self.run.draining, name.clone()) {
            let timer = cx.service::<TimerV1>();
            cx.run(async move { timer.wait(Caller::default(), Wait { millis: DRAIN_MS }).await }, move |_| Act::Drained(name));
        }
    }

    pub fn drained(&mut self, name: &str, cx: &mut Cx<Act>) {
        if take(&mut self.run.draining, &name.to_owned()) && !self.wanted_rooms().iter().any(|wanted| wanted == name) {
            self.hang_up(name, cx);
        }
    }

    fn hang_up(&mut self, name: &str, cx: &mut Cx<Act>) {
        if self.live.dials.remove(name).is_none() {
            return;
        }
        let links = cx.service::<LinksV1>();
        let hang_up = HangUp { name: name.to_owned() };
        cx.send(async move { links.hang_up(Caller::default(), hang_up).await });
        if let Some(link) = self.link_of(name) {
            self.closed(link, cx);
        }
    }

    pub fn dialed(&mut self, id: u64, name: String, cx: &mut Cx<Act>) {
        let key = match self.live.pair_room.as_ref().filter(|room| room.id == name) {
            Some(room) => Some(room.key()),
            None => {
                let mut kept = self.rooms.active.iter().chain(self.rooms.retiring.iter().map(|one| &one.room));
                let Some(room) = kept.find(|room| room.id == name) else {
                    self.live.dials.insert(name.clone(), String::new());
                    self.hang_up(&name, cx);
                    return;
                };
                room.secret().map(RoomKey::Kept)
            }
        };
        if self.is_active_dial(&name) && self.run.relay != RelayState::Refused {
            self.run.relay = RelayState::Connecting;
        }
        self.live.links.insert(id, Link { id, kind: LinkKind::Relay, dial: name.clone(), ..Link::default() });
        let access_code = self.run.access_code.clone();
        let entering = Entering { room: name, key, desktop: self.book.desktop_id.clone(), access_code, now_ms: cx.now_ms() };
        let crypto = cx.service::<CryptoV1>();
        cx.run(join(crypto, entering), move |made| Act::JoinMade { link: id, made });
    }

    pub fn join_made(&mut self, id: u64, made: Result<String, Failure>, cx: &mut Cx<Act>) {
        let Some(link) = self.live.links.get(&id).filter(|link| !link.joined) else { return };
        match made {
            Ok(text) => send(cx, id, text),
            Err(failure) if failure.code == "gone" => {
                let name = link.dial.clone();
                self.hang_up(&name, cx);
                self.rooms.retiring.retain(|one| one.room.id != name);
                if self.is_active_dial(&name) {
                    self.rooms.active = None;
                }
                self.sync_dials(cx);
            }
            Err(failure) => self.relay_refused(id, &failure.code),
        }
    }

    pub fn relay_joined(&mut self, id: u64, cx: &mut Cx<Act>) {
        let Some(link) = self.live.links.get_mut(&id) else { return };
        link.joined = true;
        let name = link.dial.clone();
        if self.is_active_dial(&name) {
            self.run.relay = RelayState::Online;
            self.run.relay_error.clear();
        }
        if self.live.pair_room.as_ref().is_some_and(|room| room.id == name) {
            self.pair_room_ready(cx);
        }
    }

    pub fn relay_refused(&mut self, id: u64, code: &str) {
        let active = self.live.links.get(&id).is_some_and(|link| self.is_active_dial(&link.dial));
        if active {
            self.run.relay = RelayState::Refused;
            self.run.relay_error = crate::wire::cut(code, 64);
        }
    }

    pub fn dial_failed(&mut self, name: &str) {
        if self.is_active_dial(name) && self.run.relay != RelayState::Refused {
            self.run.relay = RelayState::Offline;
        }
    }

    pub fn turn_room(&mut self, cx: &mut Cx<Act>) {
        if self.rooms.active.is_some() {
            self.turn_due = true;
            self.make_room(cx);
        }
    }

    fn make_room(&mut self, cx: &mut Cx<Act>) {
        if !std::mem::replace(&mut self.run.making_room, true) {
            let (crypto, timer) = (cx.service::<CryptoV1>(), cx.service::<TimerV1>());
            cx.run(new_room(crypto, timer), Act::RoomMade);
        }
    }

    pub fn room_made(&mut self, made: Result<Room, Failure>, cx: &mut Cx<Act>) {
        self.run.making_room = false;
        self.run.room_lost = made.is_err();
        if let Ok(room) = made {
            self.turn_due = false;
            let before = self.rooms.secrets();
            let left: Vec<String> = self.book.devices.iter().map(|device| device.id.clone()).collect();
            if self.rooms.active.is_none() {
                self.rooms.active = Some(room);
            } else {
                self.rooms.turn(room, &left, cx.now_ms(), self.live.last_talk);
            }
            self.forget_rooms(&before, cx);
            self.sync_dials(cx);
        }
        self.sync_timer(cx);
    }

    pub fn settle_rooms(&mut self, cx: &mut Cx<Act>) {
        let before = self.rooms.secrets();
        let verified: Vec<(String, u64)> =
            self.live.talks.iter().filter(|talk| talk.verified).map(|talk| (talk.device.clone(), talk.no)).collect();
        if self.rooms.settle(&verified, cx.now_ms()) {
            self.forget_rooms(&before, cx);
            self.sync_dials(cx);
        }
    }

    fn forget_rooms(&self, before: &[String], cx: &mut Cx<Act>) {
        let now = self.rooms.secrets();
        for name in before.iter().filter(|name| !now.contains(name)).cloned() {
            let secrets = cx.service::<SecretsV1>();
            cx.send(async move { secrets.remove(Caller::default(), Remove { name }).await });
        }
    }

    pub fn open_pair_room(&mut self, no: u64, cx: &mut Cx<Act>) {
        let crypto = cx.service::<CryptoV1>();
        cx.run(async move { crypto.make(Caller::default(), ()).await }, move |made| Act::PairRoomMade { no, made });
    }

    pub fn pair_room_made(&mut self, no: u64, made: Result<Pair, Failure>, cx: &mut Cx<Act>) {
        let Ok(pair) = made else {
            self.show_code(no, cx);
            return;
        };
        if self.run.pairing != Some(no) {
            forget(cx, vec![pair.key]);
            return;
        }
        self.live.pair_room = Some(PairRoom { id: room_of(&pair.public.0), key: pair.key, public: pair.public.0 });
        self.sync_dials(cx);
        let timer = cx.service::<TimerV1>();
        cx.run(async move { timer.wait(Caller::default(), Wait { millis: PAIR_READY_MS }).await }, move |_| Act::PairRoomReady(no));
    }

    fn pair_room_ready(&mut self, cx: &mut Cx<Act>) {
        if let Some(no) = self.run.pairing {
            self.show_code(no, cx);
        }
    }

    pub fn close_pair_room(&mut self, cx: &mut Cx<Act>) {
        if let Some(room) = self.live.pair_room.take() {
            forget(cx, vec![room.key]);
            self.hang_up(&room.id, cx);
        }
    }

    pub fn tidy_pair_room(&mut self, cx: &mut Cx<Act>) {
        let Some(room) = &self.live.pair_room else { return };
        let link = self.link_of(&room.id);
        let greeting = self.run.greeting.iter().any(|(on, _)| Some(*on) == link);
        let used = greeting || self.is_talking_in(&room.id);
        if self.run.pairing.is_none() && self.run.shown.is_none() && !self.run.tokens.waiting(cx.now_ms()) && !used {
            self.close_pair_room(cx);
        }
    }
}

fn ping(now_ms: u64) -> String {
    format!(r#"{{"type":"ping","ts":{now_ms}}}"#)
}

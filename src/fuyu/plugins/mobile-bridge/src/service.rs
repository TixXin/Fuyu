use fuyu_contracts_agents::keep_awake::Phone;
use fuyu_plugin::Cx;
use fuyu_plugin::api::{Caller, Failure};
use fuyu_system_base::timer::{Cancel, Every, Wait};
use fuyu_system_machine::crypto::{Load, Pair};
use fuyu_system_machine::secrets::{Get, Remove, Secret, SecretsV1, Set};
use fuyu_system_net::links::codes::TAKEN;
use fuyu_system_net::links::{self, Listening};

use crate::address::announce;
use crate::config::Config;
use crate::gate::{close, forget};
use crate::old::{Found, fetch};
use crate::relay::MAX_FRAME;
use crate::services::{AgentsV1, ApprovalsV1, CryptoV1, FsV1, KeepAwakeV1, LanV1, LegacyV1, LinksV1, PowerV1, TimerV1, TodosV1};
use crate::state::{Identity, Listen, Live, Trouble};
use crate::wire::b64;
use crate::{Act, MobileBridge};

pub const BEAT: &str = "beat";
pub const IDENTITY: &str = "identity";
pub const ACCESS_CODE: &str = "relayAccessCode";

const BEAT_MS: u64 = 60_000;
const RETRY_MS: u64 = 15_000;
const MAX_LINKS: u32 = 16;
const JOIN_MS: u32 = 10_000;
const PING_MS: u32 = 30_000;
const PORTS: u16 = 10;
const MAX_ACCESS_CODE: usize = 256;

impl MobileBridge {
    pub fn is_running(&self) -> bool {
        let reachable = self.live.listen.is_some() || self.wanted_port().is_none();
        self.config.enabled && self.imported && self.live.identity.is_some() && self.run.trouble.is_none() && reachable
    }

    pub fn refresh(&mut self, cx: &mut Cx<Act>) {
        self.config = Config::read(cx, &self.run.here.host);
        if !self.imported && self.run.trouble.is_none() {
            self.fetch_old(cx);
            return;
        }
        if !self.config.enabled {
            self.shut(cx);
            return;
        }
        if self.run.base.is_empty() {
            self.run.base = vec![
                cx.watch(LinksV1::happened(), (), Act::Happened),
                cx.watch(LanV1::here(), (), Act::Here),
                cx.watch(TimerV1::due(), (), Act::Due),
            ];
        }
        if self.live.identity.is_none() {
            self.load_identity(cx);
            return;
        }
        if !self.run.access_known {
            self.load_access_code(cx);
        }
        if !self.config.lan || !self.config.discoverable {
            self.stop_asking(cx);
        }
        self.sync_listen(cx);
        self.sync_announce(cx);
        self.sync_dials(cx);
        self.tell_phone(cx);
        self.sync_feeds(cx);
        self.sync_timer(cx);
    }

    fn shut(&mut self, cx: &mut Cx<Act>) {
        self.cancel_pairing(cx);
        self.stop_asking(cx);
        self.hang_up_all(cx);
        self.stop_listening(cx);
        self.sync_announce(cx);
        let mut keys: Vec<u64> = self.live.talks.iter().flat_map(|talk| [talk.keys.send, talk.keys.receive]).collect();
        keys.extend(self.live.identity.iter().map(|identity| identity.key));
        if !keys.is_empty() {
            forget(cx, keys);
        }
        let live = std::mem::take(&mut self.live);
        self.live = Live { nonces: live.nonces, limits: live.limits, once: live.once, last_talk: live.last_talk, ..Live::default() };
        self.tell_phone(cx);
        self.sync_feeds(cx);
        self.sync_timer(cx);
        for watch in std::mem::take(&mut self.run.base) {
            cx.unwatch(watch);
        }
        self.run.access_known = false;
        self.run.loading = false;
        self.run.trouble = self.run.trouble.filter(|_| !self.imported);
        self.run.lanes.clear();
        self.run.inboxes.clear();
        self.run.greeting.clear();
        self.run.sending.clear();
        self.run.no_address = false;
    }

    pub fn sync_held(&mut self, cx: &mut Cx<Act>) {
        let mut keys: Vec<u64> = self.live.talks.iter().flat_map(|talk| [talk.keys.send, talk.keys.receive]).collect();
        keys.extend(self.live.identity.iter().map(|identity| identity.key));
        keys.extend(self.live.pair_room.iter().map(|room| room.key));
        let told = self.run.held.as_ref();
        if told == Some(&keys) || (told.is_none() && !self.config.enabled) {
            return;
        }
        self.run.held = Some(keys.clone());
        let crypto = cx.service::<CryptoV1>();
        cx.send(async move { crypto.hold(Caller::default(), keys).await });
    }

    pub fn fetch_old(&mut self, cx: &mut Cx<Act>) {
        if std::mem::replace(&mut self.run.importing, true) {
            return;
        }
        let (legacy, fs, secrets) = (cx.service::<LegacyV1>(), cx.service::<FsV1>(), cx.service::<SecretsV1>());
        cx.run(fetch(legacy, fs, secrets, self.skip_old_book, cx.now_ms()), Act::OldFetched);
    }

    pub fn old_fetched(&mut self, found: Result<Found, Trouble>, cx: &mut Cx<Act>) {
        self.run.importing = false;
        match found {
            Ok(found) => {
                self.book = found.book;
                self.rooms = found.rooms;
                self.imported = true;
                self.book.start();
                if self.run.trouble.take().is_some() {
                    self.stop_listening(cx);
                }
            }
            Err(trouble) => {
                self.run.trouble = Some(trouble);
                if trouble == Trouble::BookDamaged {
                    self.skip_old_book = true;
                } else if trouble != Trouble::KeysRefused {
                    self.retry_later(cx);
                }
            }
        }
        self.refresh(cx);
    }

    fn retry_later(&mut self, cx: &mut Cx<Act>) {
        if !std::mem::replace(&mut self.run.retrying, true) {
            let timer = cx.service::<TimerV1>();
            cx.run(async move { timer.wait(Caller::default(), Wait { millis: RETRY_MS }).await }, |_| Act::Retry);
        }
    }

    pub fn retry(&mut self, cx: &mut Cx<Act>) {
        self.run.retrying = false;
        if !self.imported {
            self.fetch_old(cx);
        } else if matches!(self.run.trouble, Some(Trouble::Keys | Trouble::KeysRefused)) {
            self.run.trouble = None;
            self.refresh(cx);
        }
    }

    fn load_identity(&mut self, cx: &mut Cx<Act>) {
        let stuck = matches!(self.run.trouble, Some(Trouble::Keys | Trouble::KeysRefused | Trouble::KeysDamaged));
        if stuck || std::mem::replace(&mut self.run.loading, true) {
            return;
        }
        let crypto = cx.service::<CryptoV1>();
        let load = Load { name: IDENTITY.to_owned(), create: true };
        cx.run(async move { crypto.load(Caller::default(), load).await }, Act::IdentityLoaded);
    }

    pub fn identity_loaded(&mut self, loaded: Result<Option<Pair>, Failure>, cx: &mut Cx<Act>) {
        let still = std::mem::take(&mut self.run.loading) && self.config.enabled && self.live.identity.is_none();
        match loaded {
            Ok(Some(pair)) if still => self.live.identity = Some(Identity { key: pair.key, public: b64(&pair.public.0) }),
            Ok(pair) => forget(cx, pair.into_iter().map(|pair| pair.key).collect()),
            Err(failure) if self.run.trouble.is_none() => {
                self.run.trouble = Some(Trouble::with_keys(&failure));
                if self.run.trouble == Some(Trouble::Keys) {
                    self.retry_later(cx);
                }
            }
            Err(_) => {}
        }
        if self.live.identity.is_some() {
            self.refresh(cx);
        }
    }

    fn load_access_code(&mut self, cx: &mut Cx<Act>) {
        let secrets = cx.service::<SecretsV1>();
        let get = Get { name: ACCESS_CODE.to_owned(), plugin: None };
        cx.run(async move { secrets.get(Caller::default(), get).await }, Act::AccessCodeRead);
    }

    pub fn access_code_read(&mut self, read: Result<Secret, Failure>, cx: &mut Cx<Act>) {
        self.run.access_unread = read.as_ref().is_err_and(|failure| failure.code != "not-found");
        let now = read.ok().map(|secret| secret.value).filter(|code| !code.is_empty());
        let before = std::mem::replace(&mut self.run.access_code, now);
        if std::mem::replace(&mut self.run.access_known, true) && before != self.run.access_code {
            self.redial(cx);
        } else {
            self.sync_dials(cx);
        }
    }

    pub fn set_access_code(&mut self, text: &str, cx: &mut Cx<Act>) {
        let value = crate::wire::cut(text.trim(), MAX_ACCESS_CODE);
        let secrets = cx.service::<SecretsV1>();
        let name = ACCESS_CODE.to_owned();
        cx.run(
            async move {
                if value.is_empty() {
                    secrets.remove(Caller::default(), Remove { name }).await
                } else {
                    secrets.set(Caller::default(), Set { name, value }).await
                }
            },
            |done| Act::AccessCodeSaved(done.is_ok()),
        );
    }

    pub fn access_code_saved(&mut self, saved: bool, cx: &mut Cx<Act>) {
        self.run.access_code_lost = !saved;
        if saved {
            self.load_access_code(cx);
        }
    }

    pub fn sync_port(&mut self, cx: &mut Cx<Act>) {
        let known = self.imported || self.run.trouble.is_some();
        if self.config.enabled && known && self.live.identity.is_some() {
            self.sync_listen(cx);
            self.sync_announce(cx);
        }
    }

    fn wanted_port(&self) -> Option<u16> {
        let run = &self.run;
        let pairing = run.pairing.is_some() || run.shown.is_some() || run.asking.is_some() || !run.greeting.is_empty();
        let paired = !self.book.devices.is_empty() || !self.live.talks.is_empty() || self.refuses();
        (self.config.lan && (self.config.discoverable || pairing || paired)).then_some(self.config.port)
    }

    pub fn sync_listen(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.wanted_port();
        let now = self.run.asked_port.or(self.live.listen.map(|listen| listen.wanted));
        let still_taken = wanted.is_none() && self.run.port_trouble.is_some() && self.config.lan && now == Some(self.config.port);
        if now == wanted || still_taken {
            return;
        }
        self.stop_listening(cx);
        if let Some(port) = wanted {
            self.run.asked_port = Some(port);
            self.listen_at(port, 0, cx);
        }
    }

    fn ports(&self, wanted: u16) -> impl Iterator<Item = u16> {
        let near = (0..PORTS).filter_map(move |more| wanted.checked_add(more));
        let known = self.known_port.filter(|known| near.clone().any(|port| port == *known));
        known.into_iter().chain(near.filter(move |port| Some(*port) != known))
    }

    fn listen_at(&mut self, wanted: u16, tried: usize, cx: &mut Cx<Act>) {
        let port = self.ports(wanted).nth(tried).unwrap_or(wanted);
        let links = cx.service::<LinksV1>();
        let listen = links::Listen {
            port,
            path: "/ws".to_owned(),
            health: r#"{"ok":true,"service":"fuyu-mobile-bridge"}"#.to_owned(),
            most: MAX_LINKS,
            max_bytes: MAX_FRAME,
            hold_ms: JOIN_MS,
            ping_ms: PING_MS,
        };
        cx.run(async move { links.listen(Caller::default(), listen).await }, move |done| Act::Listening { wanted, tried, done });
    }

    pub fn stop_listening(&mut self, cx: &mut Cx<Act>) {
        if self.run.port_trouble.take().is_none() && self.run.asked_port.is_none() && self.live.listen.is_none() {
            return;
        }
        self.run.asked_port = None;
        self.live.listen = None;
        let direct: Vec<u64> = self.live.links.values().filter(|link| !link.kind.is_shared()).map(|link| link.id).collect();
        for link in direct {
            close(cx, link, 1001, "bridge stopped");
            self.closed(link, cx);
        }
        let links = cx.service::<LinksV1>();
        cx.send(async move { links.unlisten(Caller::default(), ()).await });
    }

    pub fn listening(&mut self, wanted: u16, tried: usize, done: Result<Listening, Failure>, cx: &mut Cx<Act>) {
        if self.run.asked_port != Some(wanted) || self.run.port_trouble.is_some() {
            return;
        }
        match done {
            Ok(listening) => {
                self.run.asked_port = None;
                self.live.listen = Some(Listen { wanted, port: listening.port });
            }
            Err(failure) if failure.code == TAKEN && self.ports(wanted).nth(tried + 1).is_some() => {
                self.listen_at(wanted, tried + 1, cx);
                return;
            }
            Err(failure) => {
                self.run.port_trouble = Some(if failure.code == TAKEN { Trouble::PortInUse } else { Trouble::ListenFailed });
                if std::mem::take(&mut self.run.pairing_waits) {
                    self.run.pairing = None;
                }
            }
        }
        self.refresh(cx);
        if std::mem::take(&mut self.run.pairing_waits) {
            self.go_on_pairing(cx);
        }
    }

    fn sync_announce(&mut self, cx: &mut Cx<Act>) {
        let listen = self.live.listen.filter(|_| self.is_running() && self.config.discoverable);
        let wanted = listen.zip(self.live.identity.as_ref()).map(|(listen, identity)| {
            announce(&self.book.desktop_id, &self.config.name, &identity.public, listen)
        });
        if wanted == self.run.announced {
            return;
        }
        let lan = cx.service::<LanV1>();
        self.run.announced.clone_from(&wanted);
        match wanted {
            Some(announce) => cx.send(async move { lan.announce(Caller::default(), announce).await }),
            None => cx.send(async move { lan.quiet(Caller::default(), ()).await }),
        }
    }

    pub fn is_phone_here(&self) -> bool {
        self.live.talks.iter().any(|talk| talk.verified)
    }

    pub fn talks_changed(&mut self, cx: &mut Cx<Act>) {
        self.settle_rooms(cx);
        self.tidy_pair_room(cx);
        let here: Vec<String> = self.live.talks.iter().filter(|talk| talk.verified).map(|talk| talk.device.clone()).collect();
        self.live.watching.retain(|watching| here.contains(&watching.device));
        self.tell_phone(cx);
        self.sync_feeds(cx);
        self.sync_timer(cx);
    }

    fn tell_phone(&mut self, cx: &mut Cx<Act>) {
        let now = Phone { connected: self.is_phone_here(), keep_awake: self.config.keep_awake };
        let before = self.run.told_phone;
        if now == before || (!now.connected && !before.connected) {
            return;
        }
        self.say_phone(now, cx);
    }

    fn say_phone(&mut self, phone: Phone, cx: &mut Cx<Act>) {
        self.run.told_phone = phone;
        let awake = cx.service::<KeepAwakeV1>();
        cx.send(async move { awake.phone(Caller::default(), phone).await });
    }

    pub fn sync_timer(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.config.enabled && (self.is_phone_here() || self.turn_due);
        if std::mem::replace(&mut self.run.beating, wanted) == wanted {
            return;
        }
        let timer = cx.service::<TimerV1>();
        if wanted {
            cx.send(async move { timer.every(Caller::default(), Every { id: BEAT.to_owned(), millis: BEAT_MS }).await });
        } else {
            cx.send(async move { timer.cancel(Caller::default(), Cancel { id: BEAT.to_owned() }).await.map(drop) });
        }
    }

    pub fn beat(&mut self, cx: &mut Cx<Act>) {
        self.tell_phones_again();
        if self.is_phone_here() {
            self.say_phone(Phone { connected: true, keep_awake: self.config.keep_awake }, cx);
        }
        self.settle_rooms(cx);
        if self.turn_due {
            self.turn_room(cx);
        }
    }

    fn sync_feeds(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.is_phone_here();
        if wanted == !self.run.feeds.is_empty() {
            return;
        }
        if wanted {
            self.run.feeds = vec![
                cx.watch(AgentsV1::sessions(), (), Act::Sessions),
                cx.watch(ApprovalsV1::arrived(), (), Act::Arrived),
                cx.watch(ApprovalsV1::closed(), (), Act::ApprovalClosed),
                cx.watch(TodosV1::changed(), (), Act::Todos),
                cx.watch(KeepAwakeV1::status(), (), Act::Awake),
                cx.watch(PowerV1::lock(), (), |()| Act::Locked(true)),
                cx.watch(PowerV1::unlock(), (), |()| Act::Locked(false)),
            ];
            return;
        }
        for watch in std::mem::take(&mut self.run.feeds) {
            cx.unwatch(watch);
        }
        self.run.sessions = None;
        self.run.awake = None;
        self.run.reading.clear();
        self.run.read_again.clear();
    }
}

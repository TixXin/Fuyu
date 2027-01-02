use std::{
    collections::{BTreeMap, HashMap, HashSet},
    net::{IpAddr, Ipv4Addr},
    sync::Arc,
    time::Duration,
};

use fuyu_system_base::{Failure, Out};
use fuyu_system_net::lan::Found;
use socket2::SockRef;
use tokio::{
    net::UdpSocket,
    sync::{Notify, watch},
    time::{Instant, sleep_until},
};

use super::{
    announce::{Addresses, LocalPorts, Reach, is_near},
    dns::{
        A, AAAA, ANY, BrowseTarget, GROUP, IncomingData, IncomingRecord, PORT, PTR, TXT,
        read_response, write_query,
    },
};

const AGAIN: Duration = Duration::from_secs(30);
const FIRST_ASKED: [Duration; 3] = [
    Duration::ZERO,
    Duration::from_secs(1),
    Duration::from_secs(3),
];
const FOLLOW_UP_COOLDOWN: Duration = Duration::from_secs(1);
const CACHE_FLUSH_GRACE: Duration = Duration::from_secs(1);
const LARGEST: usize = 9000;
const MAX_INSTANCES: usize = 256;
const MAX_HOSTS: usize = 512;
const MAX_ADDRESSES: usize = 16;
const LONGEST_TTL: u32 = 24 * 60 * 60;
const QUESTIONS_AT_ONCE: usize = 16;

type SrvRecord = (String, u16, Instant);
type TxtRecord = (Vec<String>, Instant);
type AddrRecord = (IpAddr, Instant, Instant);
type FollowUps = Vec<(Vec<String>, u16)>;

#[derive(Default)]
struct Entry {
    ptr_until: Option<Instant>,
    srv: Option<SrvRecord>,
    txt: Option<TxtRecord>,
    emitted: Option<Found>,
    asked_at: Option<Instant>,
}

#[derive(Default)]
struct HostEntry {
    addresses: Vec<AddrRecord>,
    asked_at: Option<Instant>,
}

pub(super) struct Table {
    target: BrowseTarget,
    instances: BTreeMap<String, Entry>,
    hosts: HashMap<String, HostEntry>,
}

impl Table {
    pub(super) fn new(target: BrowseTarget) -> Self {
        Self {
            target,
            instances: BTreeMap::new(),
            hosts: HashMap::new(),
        }
    }

    pub(super) fn ingest(
        &mut self,
        records: &[IncomingRecord],
        now: Instant,
        out: &Out<Found>,
    ) -> Result<FollowUps, ()> {
        let mut flushed_v4 = HashSet::new();
        let mut flushed_v6 = HashSet::new();
        for record in records {
            match &record.data {
                IncomingData::Addr(ip) => {
                    self.apply_addr(record, *ip, now, &mut flushed_v4, &mut flushed_v6);
                }
                IncomingData::Ptr(pointed) if self.target.is_query(&record.name) => {
                    self.apply_ptr(pointed, record.ttl, now);
                }
                _ => {}
            }
        }
        for record in records {
            match &record.data {
                IncomingData::Srv { port, target } => {
                    self.apply_srv(&record.name, *port, target, record.ttl, now);
                }
                IncomingData::Txt(texts) => {
                    self.apply_txt(&record.name, texts, record.ttl, now);
                }
                _ => {}
            }
        }
        self.reconcile(now, out)
    }

    fn apply_addr(
        &mut self,
        record: &IncomingRecord,
        ip: IpAddr,
        now: Instant,
        flushed_v4: &mut HashSet<String>,
        flushed_v6: &mut HashSet<String>,
    ) {
        if record.name.is_empty() {
            return;
        }
        let key = record.name.join(".").to_ascii_lowercase();
        if record.ttl == 0 {
            if let Some(host) = self.hosts.get_mut(&key) {
                host.addresses.retain(|(known, _, _)| *known != ip);
            }
            return;
        }
        if self.hosts.len() >= MAX_HOSTS && !self.hosts.contains_key(&key) {
            return;
        }
        let host = self.hosts.entry(key.clone()).or_default();
        if record.flush {
            let grace_until = now + CACHE_FLUSH_GRACE;
            let same_family = match ip {
                IpAddr::V4(_) => flushed_v4.insert(key),
                IpAddr::V6(_) => flushed_v6.insert(key),
            };
            if same_family {
                for (known, seen, until) in &mut host.addresses {
                    if known.is_ipv4() == ip.is_ipv4()
                        && *known != ip
                        && now.duration_since(*seen) >= CACHE_FLUSH_GRACE
                    {
                        *until = (*until).min(grace_until);
                    }
                }
            }
        }
        let until = expiry(now, record.ttl);
        if let Some((_, seen, existing)) =
            host.addresses.iter_mut().find(|(known, _, _)| *known == ip)
        {
            *seen = now;
            *existing = until;
        } else if host.addresses.len() < MAX_ADDRESSES {
            host.addresses.push((ip, now, until));
        }
    }

    fn apply_ptr(&mut self, pointed: &[String], ttl: u32, now: Instant) {
        let Some(instance) = self.target.instance_of(pointed) else {
            return;
        };
        if ttl == 0 {
            if let Some(entry) = self.instances.get_mut(instance) {
                entry.ptr_until = None;
                entry.srv = None;
            }
            return;
        }
        if self.instances.len() >= MAX_INSTANCES && !self.instances.contains_key(instance) {
            return;
        }
        let entry = self.instances.entry(instance.to_owned()).or_default();
        entry.ptr_until = Some(expiry(now, ttl));
    }

    fn apply_srv(&mut self, name: &[String], port: u16, target: &[String], ttl: u32, now: Instant) {
        let Some(instance) = self.target.instance_of(name) else {
            return;
        };
        if ttl == 0 {
            if let Some(entry) = self.instances.get_mut(instance) {
                entry.srv = None;
            }
            return;
        }
        if port == 0 || target.is_empty() {
            return;
        }
        if self.target.subtype && !self.instances.contains_key(instance) {
            return;
        }
        if self.instances.len() >= MAX_INSTANCES && !self.instances.contains_key(instance) {
            return;
        }
        let entry = self.instances.entry(instance.to_owned()).or_default();
        entry.srv = Some((target.join("."), port, expiry(now, ttl)));
    }

    fn apply_txt(&mut self, name: &[String], texts: &[String], ttl: u32, now: Instant) {
        let Some(instance) = self.target.instance_of(name) else {
            return;
        };
        if ttl == 0 {
            if let Some(entry) = self.instances.get_mut(instance) {
                entry.txt = None;
            }
            return;
        }
        if self.target.subtype && !self.instances.contains_key(instance) {
            return;
        }
        if self.instances.len() >= MAX_INSTANCES && !self.instances.contains_key(instance) {
            return;
        }
        let entry = self.instances.entry(instance.to_owned()).or_default();
        entry.txt = Some((texts.to_vec(), expiry(now, ttl)));
    }

    pub(super) fn reconcile(&mut self, now: Instant, out: &Out<Found>) -> Result<FollowUps, ()> {
        for host in self.hosts.values_mut() {
            host.addresses.retain(|(_, _, until)| *until > now);
        }
        self.hosts
            .retain(|_, host| !host.addresses.is_empty() || host.asked_at.is_some_and(|at| now.duration_since(at) < AGAIN));
        let mut follow_ups = Vec::new();
        let mut dead = Vec::new();
        for (name, entry) in &mut self.instances {
            if entry.ptr_until.is_some_and(|until| until <= now) {
                entry.ptr_until = None;
            }
            if entry.srv.as_ref().is_some_and(|(_, _, until)| *until <= now) {
                entry.srv = None;
            }
            if entry.txt.as_ref().is_some_and(|(_, until)| *until <= now) {
                entry.txt = None;
            }
            let subtype_lost = self.target.subtype && entry.ptr_until.is_none();
            if (entry.ptr_until.is_none() && entry.srv.is_none()) || subtype_lost {
                emit_gone(&mut entry.emitted, out)?;
                dead.push(name.clone());
                continue;
            }
            let Some((host, port, _)) = &entry.srv else {
                emit_gone(&mut entry.emitted, out)?;
                if ready_to_ask(entry.asked_at, now) {
                    entry.asked_at = Some(now);
                    follow_ups.push((self.target.instance_labels(name), ANY));
                }
                continue;
            };
            let host_key = host.to_ascii_lowercase();
            let addresses = sorted_addresses(self.hosts.get(&host_key));
            if addresses.is_empty() {
                emit_gone(&mut entry.emitted, out)?;
                let slot = self.hosts.entry(host_key).or_default();
                if ready_to_ask(slot.asked_at, now) {
                    slot.asked_at = Some(now);
                    let labels: Vec<String> = host.split('.').map(str::to_owned).collect();
                    follow_ups.push((labels.clone(), A));
                    follow_ups.push((labels, AAAA));
                }
                continue;
            }
            if entry.txt.is_none() && ready_to_ask(entry.asked_at, now) {
                entry.asked_at = Some(now);
                follow_ups.push((self.target.instance_labels(name), TXT));
            }
            let txt = entry.txt.as_ref().map_or_else(Vec::new, |(items, _)| items.clone());
            let current = Found::new()
                .with_name(name.clone())
                .with_host(host.clone())
                .with_addresses(addresses)
                .with_port(*port)
                .with_txt(txt)
                .with_gone(false);
            if entry.emitted.as_ref() != Some(&current) {
                out.send(&current).map_err(|_| ())?;
                entry.emitted = Some(current);
            }
        }
        for name in dead {
            self.instances.remove(&name);
        }
        Ok(follow_ups)
    }

    fn next_expiry(&self) -> Option<Instant> {
        let inst = self.instances.values().flat_map(|entry| {
            [
                entry.ptr_until,
                entry.srv.as_ref().map(|(_, _, until)| *until),
                entry.txt.as_ref().map(|(_, until)| *until),
            ]
            .into_iter()
            .flatten()
        });
        let addrs = self
            .hosts
            .values()
            .flat_map(|host| host.addresses.iter().map(|(_, _, until)| *until));
        inst.chain(addrs).min()
    }
}

fn expiry(now: Instant, ttl: u32) -> Instant {
    now + Duration::from_secs(u64::from(ttl.clamp(1, LONGEST_TTL)))
}

fn ready_to_ask(asked_at: Option<Instant>, now: Instant) -> bool {
    asked_at.is_none_or(|at| now.duration_since(at) >= FOLLOW_UP_COOLDOWN)
}

fn emit_gone(emitted: &mut Option<Found>, out: &Out<Found>) -> Result<(), ()> {
    if let Some(mut last) = emitted.take() {
        last.gone = true;
        out.send(&last).map_err(|_| ())?;
    }
    Ok(())
}

fn sorted_addresses(host: Option<&HostEntry>) -> Vec<String> {
    let Some(host) = host else {
        return Vec::new();
    };
    let mut ips: Vec<IpAddr> = host.addresses.iter().map(|(ip, _, _)| *ip).collect();
    ips.sort_by_key(|ip| match ip {
        IpAddr::V4(v4) => (0u8, v4.octets().to_vec()),
        IpAddr::V6(v6) => (1u8, v6.octets().to_vec()),
    });
    ips.dedup();
    ips.into_iter().map(|ip| ip.to_string()).collect()
}

pub struct Browser {
    pub socket: UdpSocket,
    pub reach: Reach,
    pub target: BrowseTarget,
    pub addresses: Addresses,
    pub local_peers: LocalPorts,
    pub changed: Arc<Notify>,
}

impl Browser {
    pub async fn run(self, out: Out<Found>, mut stopped: watch::Receiver<()>) -> Result<(), Failure> {
        let mut joined: Vec<Ipv4Addr> = Vec::new();
        let initial = self.now().await;
        self.join(&mut joined, initial);
        let mut table = Table::new(self.target.clone());
        let mut left = FIRST_ASKED.len();
        let began = Instant::now();
        let mut look = began + AGAIN;
        let mut periodic = began;
        let mut packet = vec![0; LARGEST];
        loop {
            let ask_at = FIRST_ASKED
                .get(FIRST_ASKED.len() - left)
                .map_or(periodic, |after| began + *after);
            let expire_at = table.next_expiry();
            tokio::select! {
                _ = stopped.changed() => return Ok(()),
                () = self.changed.notified() => look = Instant::now(),
                () = sleep_until(look) => {
                    look = Instant::now() + AGAIN;
                    let now_cards = self.now().await;
                    if self.join(&mut joined, now_cards) {
                        self.ask_ptr(&joined).await;
                    }
                }
                () = sleep_until(ask_at) => {
                    left = left.saturating_sub(1);
                    if left == 0 {
                        periodic = Instant::now() + AGAIN;
                    }
                    let Ok(follow_ups) = table.reconcile(Instant::now(), &out) else {
                        return Ok(());
                    };
                    self.ask_ptr(&joined).await;
                    self.follow_up(&joined, &follow_ups).await;
                }
                () = async {
                    match expire_at {
                        Some(at) => sleep_until(at).await,
                        None => std::future::pending().await,
                    }
                } => {
                    let Ok(follow_ups) = table.reconcile(Instant::now(), &out) else {
                        return Ok(());
                    };
                    self.follow_up(&joined, &follow_ups).await;
                }
                got = self.socket.recv_from(&mut packet) => {
                    let Ok((length, from)) = got else {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    };
                    if !is_near(from.ip()) {
                        continue;
                    }
                    let Some(records) = read_response(&packet[..length]) else {
                        continue;
                    };
                    let Ok(follow_ups) = table.ingest(&records, Instant::now(), &out) else {
                        return Ok(());
                    };
                    self.follow_up(&joined, &follow_ups).await;
                }
            }
        }
    }

    async fn now(&self) -> Vec<Ipv4Addr> {
        let read = Arc::clone(&self.addresses);
        tokio::task::spawn_blocking(move || read())
            .await
            .unwrap_or_default()
    }

    fn join(&self, joined: &mut Vec<Ipv4Addr>, now: Vec<Ipv4Addr>) -> bool {
        if *joined == now {
            return false;
        }
        if self.reach == Reach::Network {
            for address in joined.iter().filter(|address| !now.contains(address)) {
                let _ = self.socket.leave_multicast_v4(GROUP, *address);
            }
            for address in now.iter().filter(|address| !joined.contains(address)) {
                let _ = self.socket.join_multicast_v4(GROUP, *address);
            }
        }
        *joined = now;
        true
    }

    async fn follow_up(&self, joined: &[Ipv4Addr], follow_ups: &[(Vec<String>, u16)]) {
        for some in follow_ups.chunks(QUESTIONS_AT_ONCE) {
            let questions: Vec<(&[String], u16)> = some
                .iter()
                .map(|(labels, kind)| (labels.as_slice(), *kind))
                .collect();
            self.send_questions(joined, &questions).await;
        }
    }

    async fn ask_ptr(&self, joined: &[Ipv4Addr]) {
        let query = [(self.target.query.as_slice(), PTR)];
        self.send_questions(joined, &query).await;
    }

    async fn send_questions(&self, joined: &[Ipv4Addr], questions: &[(&[String], u16)]) {
        let bytes = write_query(questions);
        if self.reach == Reach::ThisComputer {
            for port in (self.local_peers)() {
                let _ = self
                    .socket
                    .send_to(&bytes, (Ipv4Addr::LOCALHOST, port))
                    .await;
            }
            return;
        }
        if joined.is_empty() {
            let _ = self.socket.send_to(&bytes, (GROUP, PORT)).await;
            return;
        }
        for address in joined {
            if SockRef::from(&self.socket)
                .set_multicast_if_v4(address)
                .is_ok()
            {
                let _ = self.socket.send_to(&bytes, (GROUP, PORT)).await;
            }
        }
    }
}

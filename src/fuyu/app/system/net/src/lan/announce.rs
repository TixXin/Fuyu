use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use app_system_base::Error;
use fuyu_system_base::Failure;
use socket2::{Domain, Protocol, SockRef, Socket, Type};
use tokio::{
    net::UdpSocket,
    sync::{Notify, watch},
    time::{Instant, sleep_until, timeout},
};

use super::dns::{GROUP, PORT, Question, Reply, Service, read_query};

const LEGACY_TTL: u32 = 10;
const AGAIN: Duration = Duration::from_secs(30);
const FIRST_TOLD: [Duration; 3] = [
    Duration::ZERO,
    Duration::from_secs(1),
    Duration::from_secs(3),
];
const GOODBYE: Duration = Duration::from_secs(1);
const REPLIES: f64 = 20.0;
const REPLIES_BACK: f64 = 5.0;
const LARGEST: usize = 9000;

pub type Addresses = Arc<dyn Fn() -> Vec<Ipv4Addr> + Send + Sync>;
pub type LocalPorts = Arc<dyn Fn() -> Vec<u16> + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Network,
    ThisComputer,
}

pub fn open(reach: Reach) -> Result<UdpSocket, Failure> {
    let failed = |error: std::io::Error| Error::failed(format!("no multicast DNS: {error}"));
    let at = match reach {
        Reach::Network => SocketAddr::from((Ipv4Addr::UNSPECIFIED, PORT)),
        Reach::ThisComputer => SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
    };
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).map_err(failed)?;
    socket.set_nonblocking(true).map_err(failed)?;
    if reach == Reach::Network {
        socket.set_reuse_address(true).map_err(failed)?;
        #[cfg(unix)]
        socket.set_reuse_port(true).map_err(failed)?;
        socket.set_multicast_ttl_v4(255).map_err(failed)?;
        socket.set_multicast_loop_v4(true).map_err(failed)?;
    }
    socket.bind(&at.into()).map_err(failed)?;
    Ok(UdpSocket::from_std(socket.into()).map_err(failed)?)
}

pub struct Announcer {
    pub socket: UdpSocket,
    pub reach: Reach,
    pub service: Service,
    pub addresses: Addresses,
    pub local_listeners: LocalPorts,
    pub changed: Arc<Notify>,
}

impl Announcer {
    pub async fn run(self, mut stopped: watch::Receiver<()>) {
        let mut joined: Vec<Ipv4Addr> = Vec::new();
        let mut room = (REPLIES, Instant::now());
        let initial = tokio::select! {
            _ = stopped.changed() => return,
            now = self.now() => now,
        };
        self.join(&mut joined, initial);
        let mut left = FIRST_TOLD.len();
        let began = Instant::now();
        let mut packet = vec![0; LARGEST];
        let mut look = began + AGAIN;
        loop {
            let told = FIRST_TOLD.get(FIRST_TOLD.len() - left);
            let tell_at = told.map_or(began + AGAIN, |after| began + *after);
            tokio::select! {
                _ = stopped.changed() => break,
                () = self.changed.notified() => look = Instant::now(),
                () = sleep_until(look) => {
                    look = Instant::now() + AGAIN;
                    let now = self.now().await;
                    if self.join(&mut joined, now) {
                        self.tell_whole(&joined, None).await;
                    }
                }
                () = sleep_until(tell_at), if left > 0 => {
                    left -= 1;
                    self.tell_whole(&joined, None).await;
                }
                got = self.socket.recv_from(&mut packet) => {
                    let Ok((length, from)) = got else {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    };
                    self.asked(&packet[..length], from, &joined, &mut room).await;
                }
            }
        }
        let _ = timeout(GOODBYE, self.tell_whole(&joined, Some(0))).await;
    }

    async fn now(&self) -> Vec<Ipv4Addr> {
        let read = Arc::clone(&self.addresses);
        let now = tokio::task::spawn_blocking(move || read()).await;
        now.unwrap_or_default()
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

    async fn send_local(&self, bytes: &[u8]) {
        for port in (self.local_listeners)() {
            let _ = self
                .socket
                .send_to(bytes, (Ipv4Addr::LOCALHOST, port))
                .await;
        }
    }

    async fn tell_whole(&self, joined: &[Ipv4Addr], ttl: Option<u32>) {
        if self.reach == Reach::ThisComputer {
            let mut reply = self.service.whole(joined);
            if let Some(ttl) = ttl {
                reply = reply.with_ttl(ttl);
            }
            self.send_local(&reply.bytes(None)).await;
            return;
        }
        for (address, reply) in per_card_whole(&self.service, joined, ttl) {
            if SockRef::from(&self.socket)
                .set_multicast_if_v4(&address)
                .is_ok()
            {
                let _ = self
                    .socket
                    .send_to(&reply.bytes(None), (GROUP, PORT))
                    .await;
            }
        }
    }

    async fn asked(
        &self,
        packet: &[u8],
        from: SocketAddr,
        joined: &[Ipv4Addr],
        room: &mut (f64, Instant),
    ) {
        let Some(query) = read_query(packet) else {
            return;
        };
        let Some(reply) = self.service.reply(&query.questions, joined) else {
            return;
        };
        let now = Instant::now();
        let back = now.duration_since(room.1).as_secs_f64() * REPLIES_BACK;
        *room = ((room.0 + back).min(REPLIES), now);
        if room.0 < 1.0 || !is_near(from.ip()) {
            return;
        }
        room.0 -= 1.0;
        let browsing_here = self.reach == Reach::ThisComputer
            && (self.local_listeners)().contains(&from.port());
        if from.port() == PORT || browsing_here {
            if self.reach == Reach::ThisComputer {
                self.send_local(&reply.bytes(None)).await;
            } else {
                for (address, card_reply) in
                    per_card_replies(&self.service, &query.questions, joined)
                {
                    if SockRef::from(&self.socket)
                        .set_multicast_if_v4(&address)
                        .is_ok()
                    {
                        let _ = self
                            .socket
                            .send_to(&card_reply.bytes(None), (GROUP, PORT))
                            .await;
                    }
                }
            }
        } else {
            let chosen = reply_for(from.ip(), joined);
            let reply = self
                .service
                .reply(&query.questions, chosen)
                .unwrap_or(reply);
            let bytes = reply.with_ttl(LEGACY_TTL).bytes(Some(&query));
            let _ = self.socket.send_to(&bytes, from).await;
        }
    }
}

pub(super) fn per_card_whole(
    service: &Service,
    joined: &[Ipv4Addr],
    ttl: Option<u32>,
) -> Vec<(Ipv4Addr, Reply)> {
    joined
        .iter()
        .copied()
        .map(|address| {
            let mut reply = service.whole(&[address]);
            if let Some(ttl) = ttl {
                reply = reply.with_ttl(ttl);
            }
            (address, reply)
        })
        .collect()
}

pub(super) fn per_card_replies(
    service: &Service,
    questions: &[Question],
    joined: &[Ipv4Addr],
) -> Vec<(Ipv4Addr, Reply)> {
    joined
        .iter()
        .copied()
        .filter_map(|address| {
            let reply = service.reply(questions, &[address])?;
            Some((address, reply))
        })
        .collect()
}

pub(super) fn reply_for(from: IpAddr, joined: &[Ipv4Addr]) -> &[Ipv4Addr] {
    if let IpAddr::V4(peer) = from
        && !peer.is_loopback()
        && let Some(found) = joined
            .iter()
            .find(|card| card.octets()[..3] == peer.octets()[..3])
    {
        return std::slice::from_ref(found);
    }
    joined
}

pub(super) fn is_near(from: IpAddr) -> bool {
    match from {
        IpAddr::V4(from) => from.is_private() || from.is_link_local() || from.is_loopback(),
        IpAddr::V6(_) => false,
    }
}

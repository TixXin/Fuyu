use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs},
    sync::Arc,
};

use app_system_base::{Error, Result};
use reqwest::{
    Url,
    dns::{Addrs, Name, Resolve, Resolving},
};

const LOCAL_ENDINGS: [&str; 5] = [
    ".home.arpa",
    ".internal",
    ".local",
    ".localdomain",
    ".localhost",
];

#[derive(Clone)]
pub struct Reach {
    pub local: Arc<dyn Fn(&str) -> bool + Send + Sync>,
    pub own_ports: Arc<dyn Fn() -> Vec<u16> + Send + Sync>,
}

impl Default for Reach {
    fn default() -> Self {
        Self {
            local: Arc::new(|_| false),
            own_ports: Arc::new(Vec::new),
        }
    }
}

impl Reach {
    pub(crate) fn may_be_local(&self, owner: &str, url: &Url) -> bool {
        if !(self.local)(owner) {
            return false;
        }
        owner.is_empty()
            || !url
                .port_or_known_default()
                .is_some_and(|port| (self.own_ports)().contains(&port))
    }
}

pub(crate) fn check(url: &Url) -> Result<()> {
    let refused =
        || Error::invalid("addresses on this computer and the local network are not requested");
    let host = url.host_str().ok_or_else(refused)?;
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.');
    let local = match host.parse::<IpAddr>() {
        Ok(address) => is_local(address),
        Err(_) => {
            let port = url.port_or_known_default().unwrap_or_default();
            is_local_name(host)
                || (host, port)
                    .to_socket_addrs()
                    .is_ok_and(|mut found| found.any(|address| is_local(address.ip())))
        }
    };
    if local { Err(refused()) } else { Ok(()) }
}

fn is_local_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    !name.contains('.') || LOCAL_ENDINGS.iter().any(|ending| name.ends_with(ending))
}

pub(crate) fn is_local(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_local_v4(address),
        IpAddr::V6(address) => is_local_v6(address),
    }
}

fn is_local_v4(address: Ipv4Addr) -> bool {
    let [first, second, third, _] = address.octets();
    address.is_loopback()
        || address.is_private()
        || address.is_link_local()
        || address.is_multicast()
        || first == 0
        || first >= 240
        || (first == 100 && (64..128).contains(&second))
        || (first, second, third) == (192, 0, 0)
}

fn is_local_v6(address: Ipv6Addr) -> bool {
    let parts = address.segments();
    let octets = address.octets();
    let last = Ipv4Addr::new(octets[12], octets[13], octets[14], octets[15]);
    match parts {
        [0, 0, 0, 0, 0, 0xffff, ..] | [0x64, 0xff9b, 0, 0, 0, 0, ..] => is_local_v4(last),
        [0, 0, 0, 0, 0, 0, high, _] if high != 0 => is_local_v4(last),
        [0x64, 0xff9b, 1, ..] => true,
        [0x2002, high, low, ..] => {
            is_local_v4(Ipv4Addr::from(u32::from(high) << 16 | u32::from(low)))
        }
        [first, ..] => {
            address.is_loopback()
                || address.is_unspecified()
                || address.is_multicast()
                || first & 0xfe00 == 0xfc00
                || first & 0xff80 == 0xfe80
        }
    }
}

pub(crate) struct Resolver {
    pub may_be_local: bool,
    pub proxy: Option<String>,
}

impl Resolve for Resolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();
        let open = self.may_be_local
            || self
                .proxy
                .as_deref()
                .is_some_and(|proxy| proxy.eq_ignore_ascii_case(&host));
        Box::pin(async move {
            let found = tokio::task::spawn_blocking(move || {
                (host.as_str(), 0)
                    .to_socket_addrs()
                    .map(|found| found.collect::<Vec<SocketAddr>>())
            })
            .await??;
            let kept: Vec<SocketAddr> = found
                .into_iter()
                .filter(|address| open || !is_local(address.ip()))
                .collect();
            if kept.is_empty() {
                return Err("the name leads only to this computer or the local network".into());
            }
            Ok(Box::new(kept.into_iter()) as Addrs)
        })
    }
}

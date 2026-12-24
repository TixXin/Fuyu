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
pub struct Local {
    pub allows: Arc<dyn Fn(&str) -> bool + Send + Sync>,
    pub own_ports: Arc<dyn Fn() -> Vec<u16> + Send + Sync>,
}

pub type Hosts = Arc<dyn Fn(&str) -> Vec<String> + Send + Sync>;

#[derive(Clone, Default)]
pub struct Reach {
    pub hosts: Option<Hosts>,
    pub local: Option<Local>,
}

impl Reach {
    pub(crate) fn listed(&self, owner: &str, url: &Url, may_be_local: bool) -> Result<()> {
        let host = bare_host(url).unwrap_or_default();
        if owner.is_empty() || (may_be_local && points_inside(host)) {
            return Ok(());
        }
        let listed = self
            .hosts
            .as_ref()
            .is_some_and(|hosts| hosts(owner).iter().any(|entry| covers(entry, host)));
        if !listed {
            return Err(Error::invalid("this host is not in the plugin's list"));
        }
        Ok(())
    }

    pub(crate) fn may_be_local(&self, owner: &str, url: &Url) -> bool {
        let Some(local) = &self.local else {
            return false;
        };
        if !(local.allows)(owner) {
            return false;
        }
        owner.is_empty()
            || !url
                .port_or_known_default()
                .is_some_and(|port| (local.own_ports)().contains(&port))
    }
}

fn bare_host(url: &Url) -> Option<&str> {
    url.host_str().map(|host| {
        host.trim_start_matches('[')
            .trim_end_matches(']')
            .trim_end_matches('.')
    })
}

fn covers(entry: &str, host: &str) -> bool {
    let entry = entry.trim().trim_end_matches('.').to_ascii_lowercase();
    if entry == "*" {
        return !host.is_empty();
    }
    match entry.strip_prefix("*.") {
        Some(domain) if host.parse::<IpAddr>().is_err() => host
            .strip_suffix(domain)
            .is_some_and(|under| under.is_empty() || under.ends_with('.')),
        Some(_) => false,
        None => entry.trim_start_matches('[').trim_end_matches(']') == host,
    }
}

fn points_inside(host: &str) -> bool {
    host.parse::<IpAddr>()
        .map_or_else(|_| is_local_name(host), is_local)
}

pub(crate) fn check(url: &Url) -> Result<()> {
    let refused =
        || Error::invalid("addresses on this computer and the local network are not requested");
    let host = bare_host(url).ok_or_else(refused)?;
    let port = url.port_or_known_default().unwrap_or_default();
    let local = points_inside(host)
        || (host.parse::<IpAddr>().is_err()
            && (host, port)
                .to_socket_addrs()
                .is_ok_and(|mut found| found.any(|address| is_local(address.ip()))));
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

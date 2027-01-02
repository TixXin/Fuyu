use std::{
    fmt,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::Arc,
};

use app_system_base::{Error, Result};
use reqwest::{
    Url,
    dns::{Addrs, Name, Resolve, Resolving},
};

use crate::proxy::{SystemSource, bare_host};

const TO_THIS_MACHINE: &str = "the server redirected to an address of this machine";
const NOT_PUBLIC: &str = "only public addresses are allowed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    Any,
    Elsewhere,
    PublicOnly { behind_a_tunnel: bool },
}

impl Scope {
    pub fn public_only(url: &Url) -> Self {
        Self::PublicOnly {
            behind_a_tunnel: url.scheme() == "https" && url.port_or_known_default() == Some(443),
        }
    }

    pub fn is_public_only(self) -> bool {
        matches!(self, Self::PublicOnly { .. })
    }
}

#[derive(Debug)]
pub struct NonPublic;

impl fmt::Display for NonPublic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(NOT_PUBLIC)
    }
}

impl std::error::Error for NonPublic {}

pub fn check(from: &Url, to: &Url, starts_here: bool, carries_a_body: bool) -> Result<()> {
    let ends_here = is_named_here(to) || (starts_here && from.host() == to.host());
    if ends_here && !starts_here {
        return Err(Error::failed(TO_THIS_MACHINE));
    }
    if !carries_a_body {
        return Ok(());
    }
    if starts_here && !ends_here {
        return Err(Error::failed(
            "a server of this machine redirected what was sent to it to another machine",
        ));
    }
    if from.scheme() == "https" && to.scheme() != "https" {
        return Err(Error::failed(
            "the server redirected what was sent to it to an address without encryption",
        ));
    }
    Ok(())
}

pub fn check_public_url(url: &Url) -> Result<()> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Error::protected(NOT_PUBLIC));
    }
    let Some(raw) = url.host_str() else {
        return Err(Error::protected(NOT_PUBLIC));
    };
    let host = bare_host(raw);
    let host = host.trim_end_matches('.');
    if let Ok(address) = host.parse::<IpAddr>() {
        return if is_public_ip(address) {
            Ok(())
        } else {
            Err(Error::protected(NOT_PUBLIC))
        };
    }
    let local_suffix = [".localhost", ".local", ".internal", ".lan", ".home.arpa"]
        .iter()
        .any(|suffix| host.ends_with(suffix));
    if !host.contains('.') || host == "home.arpa" || local_suffix {
        return Err(Error::protected(NOT_PUBLIC));
    }
    Ok(())
}

pub fn is_public_ip(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => is_public_v6(ip),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(a == 0
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_documentation()
        || ip.is_multicast()
        || a >= 240
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && matches!(b, 18 | 19)))
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let [s0, s1, s2, ..] = ip.segments();
    let global_unicast = (s0 & 0xe000) == 0x2000;
    let special = (s0 == 0x2001 && matches!(s1, 0x0000 | 0x0db8))
        || (s0 == 0x2001 && s1 == 0x0002 && s2 == 0x0000)
        || s0 == 0x2002
        || (s0 == 0x3fff && (s1 & 0xf000) == 0);
    global_unicast && !special
}

fn stands_for_a_name(address: IpAddr) -> bool {
    matches!(address.to_canonical(), IpAddr::V4(ip) if ip.octets()[0] == 198 && matches!(ip.octets()[1], 18 | 19))
}

fn keep_reachable(
    found: &mut Vec<SocketAddr>,
    behind_a_tunnel: bool,
    public: impl Fn(IpAddr) -> bool,
) -> bool {
    let tunnelled = behind_a_tunnel && found.iter().any(|one| stands_for_a_name(one.ip()));
    let beside = |address: IpAddr| matches!(address.to_canonical(), IpAddr::V6(ip) if ip.is_unique_local());
    let allowed = |address: IpAddr| public(address) || tunnelled && stands_for_a_name(address);
    if found.iter().any(|one| !allowed(one.ip()) && !(tunnelled && beside(one.ip()))) {
        return false;
    }
    found.retain(|one| allowed(one.ip()));
    !found.is_empty()
}

pub fn is_here(url: &Url, connected: Option<SocketAddr>) -> bool {
    is_named_here(url) || connected.is_some_and(|address| is_this_machine(address.ip()))
}

pub struct Names {
    pub system: Arc<dyn SystemSource>,
    pub scope: Scope,
    #[cfg(test)]
    pub simulated_public: Option<IpAddr>,
}

impl Resolve for Names {
    fn resolve(&self, name: Name) -> Resolving {
        let system = Arc::clone(&self.system);
        let scope = self.scope;
        #[cfg(test)]
        let simulated_public = self.simulated_public;
        Box::pin(async move {
            let find = move || system.resolve(name.as_str());
            let mut found = tokio::task::spawn_blocking(find).await??;
            match scope {
                Scope::Any => {}
                Scope::Elsewhere => {
                    if !found.is_empty() {
                        found.retain(|address| !is_this_machine(address.ip()));
                        if found.is_empty() {
                            return Err(TO_THIS_MACHINE.into());
                        }
                    }
                }
                Scope::PublicOnly { behind_a_tunnel } => {
                    if found.is_empty() {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::NotFound,
                            "no addresses found",
                        )
                        .into());
                    }
                    #[cfg(test)]
                    let public = |address: IpAddr| {
                        simulated_public.is_some_and(|ok| address.to_canonical() == ok.to_canonical())
                            || is_public_ip(address)
                    };
                    #[cfg(not(test))]
                    let public = is_public_ip;
                    if !keep_reachable(&mut found, behind_a_tunnel, public) {
                        return Err(NonPublic.into());
                    }
                }
            }
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

fn is_named_here(url: &Url) -> bool {
    let host = bare_host(url.host_str().unwrap_or_default());
    let host = host.trim_end_matches('.');
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    host.parse::<IpAddr>().is_ok_and(is_this_machine)
}

fn is_this_machine(address: IpAddr) -> bool {
    let address = address.to_canonical();
    let next_door = match address {
        IpAddr::V4(address) => address.is_link_local(),
        IpAddr::V6(address) => address.is_unicast_link_local(),
    };
    address.is_loopback() || address.is_unspecified() || next_door
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(from: &str, to: &str, carries_a_body: bool) -> bool {
        let (from, to) = (Url::parse(from).unwrap(), Url::parse(to).unwrap());
        check(&from, &to, is_here(&from, None), carries_a_body).is_ok()
    }

    #[test]
    fn a_body_never_loses_its_encryption_and_the_usual_ways_stay_open() {
        let (safe, plain) = ("https://a.example/x", "http://a.example/x");
        assert!(!allowed(safe, plain, true));
        for (from, to, carries_a_body) in [
            (safe, plain, false),
            (plain, safe, true),
            (plain, safe, false),
            (safe, "https://b.example/", true),
            (plain, "http://b.example/", true),
            (plain, "http://192.168.1.5/", true),
        ] {
            assert!(
                allowed(from, to, carries_a_body),
                "{from} {to} {carries_a_body}"
            );
        }
    }

    #[test]
    fn this_machine_and_the_others_are_kept_apart() {
        let outside = "http://a.example/";
        for here in [
            "http://localhost:1/",
            "http://localhost.:1/",
            "http://a.localhost/",
            "http://127.9.9.9/",
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://0.0.0.0/",
            "http://[::]/",
            "http://169.254.1.1/",
            "http://[fe80::1]/",
        ] {
            assert!(!allowed(outside, here, false), "{here}");
            assert!(!allowed(here, outside, true), "{here}");
            assert!(allowed(here, outside, false), "{here}");
            assert!(allowed(here, "https://localhost:2/", true), "{here}");
        }
    }

    #[test]
    fn names_answered_by_a_tunnel_open_only_for_https() {
        let at = |list: &[&str]| -> Vec<SocketAddr> {
            list.iter().map(|one| SocketAddr::new(one.parse().unwrap(), 0)).collect()
        };
        let scope = |url: &str| Scope::public_only(&Url::parse(url).unwrap());
        assert_eq!(scope("https://a.example/x"), Scope::PublicOnly { behind_a_tunnel: true });
        for plain in ["http://a.example/", "https://a.example:8443/"] {
            assert_eq!(scope(plain), Scope::PublicOnly { behind_a_tunnel: false }, "{plain}");
        }
        let keeps = |list: &[&str], tunnel: bool| {
            let mut found = at(list);
            keep_reachable(&mut found, tunnel, is_public_ip).then_some(found)
        };
        assert_eq!(keeps(&["198.18.0.9"], true), Some(at(&["198.18.0.9"])));
        assert_eq!(keeps(&["198.18.0.9", "fdfe:dcba::9"], true), Some(at(&["198.18.0.9"])));
        assert_eq!(keeps(&["198.18.0.9"], false), None);
        assert_eq!(keeps(&["198.18.0.9", "192.168.1.1"], true), None);
        assert_eq!(keeps(&["fdfe:dcba::9"], true), None);
        assert_eq!(keeps(&["93.184.216.34"], false), Some(at(&["93.184.216.34"])));
        assert!(check_public_url(&Url::parse("https://198.18.0.9/").unwrap()).is_err());
    }

    #[test]
    fn public_ip_and_url_checks_reject_private_loopback_link_local_and_special_ranges() {
        for blocked in [
            "0.0.0.0",
            "0.1.2.3",
            "10.0.0.1",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "192.0.0.1",
            "192.0.2.1",
            "192.168.1.1",
            "198.18.0.1",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.1",
            "240.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::127.0.0.1",
            "::ffff:127.0.0.1",
            "::ffff:192.168.1.1",
            "::ffff:169.254.169.254",
            "64:ff9b::10.0.0.1",
            "100::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "fec0::1",
            "ff02::1",
            "2001::1",
            "2001:2::1",
            "2001:db8::1",
            "2002:7f00:1::1",
            "3fff::1",
        ] {
            assert!(!is_public_ip(blocked.parse().unwrap()), "{blocked}");
        }
        for ok in [
            "1.1.1.1",
            "8.8.8.8",
            "93.184.216.34",
            "::ffff:93.184.216.34",
            "2001:4860:4860::8888",
            "2606:4700:4700::1111",
        ] {
            assert!(is_public_ip(ok.parse().unwrap()), "{ok}");
        }
        for bad_url in [
            "http://localhost/",
            "http://a.localhost./",
            "http://nas/",
            "http://printer.local/",
            "http://router.lan/",
            "http://app.internal/",
            "http://home.arpa/",
            "http://box.home.arpa/",
            "http://127.0.0.1./",
            "http://0x7f000001/",
            "http://2130706433/",
            "http://[::ffff:10.0.0.1]/",
        ] {
            assert!(check_public_url(&Url::parse(bad_url).unwrap()).is_err(), "{bad_url}");
        }
        for good_url in [
            "https://example.com/page",
            "http://93.184.216.34/",
            "https://[2606:4700:4700::1111]/",
        ] {
            assert!(check_public_url(&Url::parse(good_url).unwrap()).is_ok(), "{good_url}");
        }
    }
}

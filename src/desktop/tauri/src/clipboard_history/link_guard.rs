use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs},
    sync::Arc,
};

use reqwest::{
    dns::{Addrs, Name, Resolve, Resolving},
    Url,
};

pub(super) fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(v4) => is_public_v4(v4),
            None => is_public_v6(ip),
        },
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_multicast()
        || a == 0
        || a >= 240
        || (a == 100 && (64..128).contains(&b))
        || (a == 198 && (b == 18 || b == 19)))
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let first = ip.segments()[0];
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_multicast()
        || (first & 0xfe00) == 0xfc00
        || (first & 0xffc0) == 0xfe80
        || (first == 0x2001 && ip.segments()[1] == 0x0db8))
}

pub(super) fn allowed_url(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = url.host_str() else { return false };
    if let Ok(ip) = host.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>() {
        return is_public_ip(ip);
    }
    let name = host.trim_end_matches('.').to_ascii_lowercase();
    name.contains('.') && ![".localhost", ".local", ".internal", ".lan", ".home.arpa"].iter().any(|suffix| name.ends_with(suffix))
}

type Lookup = fn(&str) -> std::io::Result<Vec<SocketAddr>>;
type ResolveError = Box<dyn std::error::Error + Send + Sync>;

fn system_lookup(host: &str) -> std::io::Result<Vec<SocketAddr>> {
    (host, 0).to_socket_addrs().map(Iterator::collect)
}

fn is_proxy_fake_ip(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(ip) if ip.octets()[0] == 198 && matches!(ip.octets()[1], 18 | 19))
}

fn is_unique_local(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V6(ip) if (ip.segments()[0] & 0xfe00) == 0xfc00)
}

fn reachable(found: Vec<SocketAddr>, fake_ips: bool) -> Vec<SocketAddr> {
    let (fake, rest): (Vec<_>, Vec<_>) = found.into_iter().partition(|address| is_proxy_fake_ip(address.ip()));
    let only_public_beside = rest.iter().all(|address| is_public_ip(address.ip()) || is_unique_local(address.ip()));
    let fake = if fake_ips && only_public_beside { fake } else { Vec::new() };
    fake.into_iter().chain(rest.into_iter().filter(|address| is_public_ip(address.ip()))).collect()
}

struct Resolver {
    fake_ips: bool,
    lookup: Lookup,
}

impl Resolve for Resolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        let Self { fake_ips, lookup } = *self;
        Box::pin(async move {
            let found = tauri::async_runtime::spawn_blocking(move || lookup(&host))
                .await
                .map_err(|error| Box::new(std::io::Error::other(error.to_string())) as ResolveError)??;
            let addresses = reachable(found, fake_ips);
            if addresses.is_empty() {
                return Err("The link points to this computer or the local network.".into());
            }
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

pub(super) struct Clients {
    any: reqwest::Client,
    https: reqwest::Client,
}

impl Clients {
    pub(super) fn new(user_agent: &str) -> Result<Self, String> {
        Self::with_lookup(user_agent, system_lookup)
    }

    fn with_lookup(user_agent: &str, lookup: Lookup) -> Result<Self, String> {
        let build = |https: bool| {
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .https_only(https)
                .dns_resolver(Arc::new(Resolver { fake_ips: https, lookup }))
                .user_agent(user_agent)
                .build()
                .map_err(|error| error.to_string())
        };
        Ok(Self { any: build(false)?, https: build(true)? })
    }

    pub(super) fn for_url(&self, url: &Url) -> &reqwest::Client {
        if url.scheme() == "https" && url.port_or_known_default() == Some(443) {
            &self.https
        } else {
            &self.any
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{allowed_url, is_public_ip, reachable, Clients, Lookup, Resolver};
    use reqwest::{dns::Resolve, Url};
    use std::{
        error::Error,
        io::{self, Read, Write},
        net::{SocketAddr, TcpListener},
    };

    #[test]
    fn local_and_private_addresses_are_not_visited() {
        for ip in ["127.0.0.1", "10.0.0.8", "192.168.1.1", "172.16.4.2", "169.254.169.254", "100.64.0.1", "0.0.0.0", "::1", "fd00::1", "fe80::1", "::ffff:192.168.1.1"] {
            assert!(!is_public_ip(ip.parse().expect("ip")), "{ip}");
        }
        for ip in ["1.1.1.1", "140.82.112.3", "2606:4700::1111"] {
            assert!(is_public_ip(ip.parse().expect("ip")), "{ip}");
        }
        let allowed = |url: &str| allowed_url(&Url::parse(url).expect("url"));
        assert!(allowed("https://github.com/TixXin/fuyu"));
        assert!(!allowed("http://localhost:1420/"));
        assert!(!allowed("http://router.lan/"));
        assert!(!allowed("http://nas/"));
        assert!(!allowed("http://192.168.1.1/admin"));
        assert!(!allowed("http://[::1]:8080/"));
        assert!(!allowed("file:///C:/Windows/win.ini"));
    }
    fn addresses(list: &[&str]) -> Vec<SocketAddr> {
        list.iter().map(|ip| SocketAddr::new(ip.parse().expect("ip"), 0)).collect()
    }

    fn url(text: &str) -> Url {
        Url::parse(text).expect("url")
    }

    fn asked(link: &str, lookup: Lookup) -> String {
        let clients = Clients::with_lookup("test", lookup).expect("clients");
        let link = url(link);
        let error = tauri::async_runtime::block_on(clients.for_url(&link).get(link).send()).expect_err("nothing answers");
        let mut chain = error.to_string();
        let mut source = error.source();
        while let Some(inner) = source {
            chain = format!("{chain}: {inner}");
            source = inner.source();
        }
        chain
    }

    fn refuses_fake_ips(link: &str) -> bool {
        asked(link, |_| Ok(addresses(&["198.18.0.9"]))).contains("points to this computer or the local network")
    }

    #[test]
    fn a_proxy_fake_ip_counts_only_for_https_and_only_without_a_local_address_beside_it() {
        let fake = addresses(&["198.18.0.9", "198.19.255.254"]);
        assert_eq!(reachable(fake.clone(), true), fake);
        assert!(reachable(fake, false).is_empty());
        assert_eq!(reachable(addresses(&["2606:4700::1111", "198.18.0.9"]), true), addresses(&["198.18.0.9", "2606:4700::1111"]));
        for skipped in ["fc00::5", "fd00:6152::9"] {
            assert_eq!(reachable(addresses(&[skipped, "198.18.0.9"]), true), addresses(&["198.18.0.9"]), "{skipped}");
            assert!(reachable(addresses(&[skipped]), true).is_empty(), "{skipped}");
        }
        for local in ["10.0.0.8", "192.168.1.1", "127.0.0.1", "169.254.169.254", "100.64.0.1", "::1", "fe80::1", "::ffff:192.168.1.1", "::ffff:198.18.0.9"] {
            assert!(reachable(addresses(&["198.18.0.9", local]), true).is_empty(), "{local}");
            assert_eq!(reachable(addresses(&["1.1.1.1", local, "198.18.0.9"]), true), addresses(&["1.1.1.1"]), "{local}");
        }
    }

    #[test]
    fn plain_http_and_other_ports_never_reach_a_fake_ip() {
        for link in ["http://docs.example.com/", "http://docs.example.com:443/", "https://docs.example.com:8443/"] {
            assert!(refuses_fake_ips(link), "{link}");
        }
    }

    #[test]
    fn the_client_that_accepts_fake_ips_does_not_speak_plain_http() {
        let clients = Clients::with_lookup("test", |_| Err(io::Error::other("looked up"))).expect("clients");
        assert!(std::ptr::eq(clients.for_url(&url("https://docs.example.com:443/")), &clients.https));
        let resolver = Resolver { fake_ips: true, lookup: |_| Ok(addresses(&["198.18.0.9"])) };
        let found = tauri::async_runtime::block_on(resolver.resolve("docs.example.com".parse().expect("name"))).expect("found");
        assert_eq!(found.collect::<Vec<_>>(), addresses(&["198.18.0.9"]));
        let error = tauri::async_runtime::block_on(clients.for_url(&url("https://docs.example.com/")).get("http://docs.example.com/").send()).expect_err("plain http");
        assert!(error.is_builder(), "{error:?}");
        assert!(!allowed_url(&url("https://198.18.0.9/")));
    }

    #[test]
    fn redirects_are_handed_back_instead_of_followed() {
        let server = TcpListener::bind("127.0.0.1:0").expect("server");
        let link = url(&format!("http://{}/", server.local_addr().expect("address")));
        let answering = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().expect("request");
            let _ = stream.read(&mut [0; 2048]);
            stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: /next\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").expect("answer");
        });
        let clients = Clients::with_lookup("test", |_| Err(io::Error::other("looked up"))).expect("clients");
        let status = tauri::async_runtime::block_on(clients.for_url(&link).get(link).send()).map(|response| response.status().as_u16());
        answering.join().expect("server");
        assert_eq!(status.ok(), Some(302));
    }
}

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use reqwest::Url;

pub fn is_loopback(host: &str) -> bool {
    let host = bare(host);
    host == "localhost" || host.ends_with(".localhost") || is_loopback_address(&host)
}

pub fn is_loopback_address(host: &str) -> bool {
    host.parse::<IpAddr>()
        .is_ok_and(|ip| ip.to_canonical().is_loopback())
}

pub fn bare(host: &str) -> String {
    let host = host.trim().trim_start_matches('[').trim_end_matches(']');
    without_last_dot(host).to_ascii_lowercase()
}

fn without_last_dot(host: &str) -> &str {
    host.strip_suffix('.').unwrap_or(host)
}

pub fn parse_bypass(raw: &str) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    for item in raw.split([',', ';', '\n', '\r', ' ']) {
        let item = item.trim();
        let item = if parse_network(item).is_some() {
            item
        } else {
            let after = item.split_once("://").map_or(item, |(_, rest)| rest);
            after.split('/').next().unwrap_or(after).trim()
        };
        if !item.is_empty() && !list.iter().any(|seen| seen.eq_ignore_ascii_case(item)) {
            list.push(item.to_owned());
        }
    }
    list
}

pub fn bypasses(list: &[String], host: &str) -> bool {
    let host = bare(host);
    list.iter()
        .any(|pattern| matches(&host, &pattern.to_ascii_lowercase()))
}

fn matches(host: &str, pattern: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    if pattern == "<local>" {
        return !host.contains('.');
    }
    if let Some((network, length)) = parse_network(pattern) {
        return in_network(host, network, length);
    }
    let pattern = match pattern.rsplit_once(':') {
        Some((before, port))
            if !before.contains(':') && port.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            before
        }
        _ => pattern,
    };
    let pattern = without_last_dot(pattern.trim_start_matches('[').trim_end_matches(']'));
    if pattern.contains('*') {
        return wildcard(host, pattern)
            || pattern
                .strip_prefix("*.")
                .is_some_and(|domain| wildcard(host, domain));
    }
    let domain = pattern.strip_prefix('.').unwrap_or(pattern);
    host == domain
        || (host.parse::<IpAddr>().is_err()
            && host
                .strip_suffix(domain)
                .is_some_and(|rest| rest.ends_with('.')))
}

fn wildcard(text: &str, pattern: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(mut rest) = parts.next().and_then(|first| text.strip_prefix(first)) else {
        return false;
    };
    let mut parts = parts.peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return rest.ends_with(part);
        }
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.is_empty()
}

fn parse_network(pattern: &str) -> Option<(IpAddr, u32)> {
    let (address, length) = pattern.split_once('/')?;
    let length = length.parse::<u32>().ok()?;
    if let Ok(address) = bare(address).parse::<Ipv6Addr>() {
        return (length <= 128).then_some((IpAddr::V6(address), length));
    }
    let parts: Vec<&str> = address.split('.').collect();
    if parts.len() > 4 || length > 32 {
        return None;
    }
    let mut octets = [0u8; 4];
    for (octet, part) in octets.iter_mut().zip(parts) {
        *octet = part.parse().ok()?;
    }
    Some((IpAddr::V4(Ipv4Addr::from(octets)), length))
}

fn in_network(host: &str, network: IpAddr, length: u32) -> bool {
    match (host.parse::<IpAddr>(), network) {
        (Ok(IpAddr::V4(host)), IpAddr::V4(network)) => {
            (host.to_bits() ^ network.to_bits())
                .checked_shr(32 - length)
                .unwrap_or(0)
                == 0
        }
        (Ok(IpAddr::V6(host)), IpAddr::V6(network)) => {
            (host.to_bits() ^ network.to_bits())
                .checked_shr(128 - length)
                .unwrap_or(0)
                == 0
        }
        _ => false,
    }
}

pub fn normalize(raw: &str) -> Option<String> {
    normalize_for(raw, "https")
}

pub fn normalize_for(raw: &str, scheme: &str) -> Option<String> {
    let entries: Vec<&str> = raw
        .split(';')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .collect();
    if entries.is_empty() {
        return None;
    }
    let parsed: Vec<(Option<&str>, &str)> = entries
        .into_iter()
        .map(|entry| match entry.split_once('=') {
            Some((tag, rest))
                if !tag.is_empty() && tag.bytes().all(|byte| byte.is_ascii_alphanumeric()) =>
            {
                (Some(tag), rest)
            }
            _ => (None, entry),
        })
        .collect();
    let find_tag = |names: &[&str]| {
        names.iter().find_map(|wanted| {
            parsed.iter().find_map(|(tag, server)| {
                tag.filter(|tag| tag.eq_ignore_ascii_case(wanted))
                    .map(|_| *server)
            })
        })
    };
    let wanted = match scheme.to_ascii_lowercase().as_str() {
        "http" | "ws" => Some("http"),
        "https" | "wss" => Some("https"),
        _ => None,
    };
    let (server, default_scheme) = if let Some(server) = wanted.and_then(|tag| find_tag(&[tag])) {
        (server, "http")
    } else if let Some(server) = find_tag(&["socks5", "socks"]) {
        (server, "socks5h")
    } else if let Some((_, server)) = parsed.iter().find(|(tag, _)| tag.is_none()) {
        (*server, "http")
    } else {
        return None;
    };
    let server = server.trim().trim_end_matches('/');
    if server.is_empty() {
        return None;
    }
    let Some((written, rest)) = server.split_once("://") else {
        return Some(format!("{default_scheme}://{server}"));
    };
    let written = written.to_ascii_lowercase();
    let scheme = match written.as_str() {
        "socks" | "socks5" => "socks5h",
        other => other,
    };
    Some(format!("{scheme}://{rest}"))
}

pub fn explicit(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.contains(char::is_whitespace) {
        return None;
    }
    let (scheme, rest) = raw.split_once("://").unwrap_or(("http", raw));
    let scheme = match scheme.to_ascii_lowercase().as_str() {
        "http" => "http",
        "https" => "https",
        "socks" | "socks5" | "socks5h" => "socks5h",
        _ => return None,
    };
    let url = Url::parse(&format!("{scheme}://{rest}")).ok()?;
    let usable = url.host_str().is_some_and(|host| !host.is_empty())
        && matches!(url.path(), "" | "/")
        && url.query().is_none()
        && url.fragment().is_none();
    usable.then(|| url.as_str().trim_end_matches('/').to_owned())
}

pub fn without_account(proxy: &str) -> String {
    let (scheme, rest) = match proxy.split_once("://") {
        Some((scheme, rest)) => (Some(scheme), rest),
        None => (None, proxy),
    };
    let server = rest.rsplit_once('@').map_or(rest, |(_, server)| server);
    match scheme {
        Some(scheme) => format!("{scheme}://{server}"),
        None => server.to_owned(),
    }
}

pub fn first_hop(answer: &str) -> Option<String> {
    for entry in answer.split(';') {
        let mut words = entry.split_whitespace();
        let Some(word) = words.next() else { continue };
        let scheme = match word.to_ascii_uppercase().as_str() {
            "DIRECT" => return None,
            "PROXY" | "HTTP" => "http",
            "HTTPS" => "https",
            "SOCKS" | "SOCKS5" => "socks5h",
            "SOCKS4" | "SOCKS4A" | "QUIC" => continue,
            _ => match normalize(word) {
                Some(url) => return Some(url),
                None => continue,
            },
        };
        if let Some(server) = words.next() {
            return Some(format!("{scheme}://{server}"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_and_bypass_rules() {
        for host in [
            "localhost",
            "a.localhost",
            "127.0.0.1",
            "127.5.5.5",
            "[::1]",
            "localhost.",
            "A.Localhost.",
            "[::ffff:127.0.0.1]",
            "[::ffff:7f00:1]",
        ] {
            assert!(is_loopback(host), "{host}");
        }
        for host in [
            "localhost.example.com",
            "10.0.0.1",
            "[::ffff:10.0.0.1]",
            ".",
        ] {
            assert!(!is_loopback(host), "{host}");
        }
        let list =
            parse_bypass("<local>; *.corp.example, 10.0.0.0/8 https://plain.test:8080/x .dot.test");
        for host in [
            "intranet",
            "a.corp.example",
            "corp.example",
            "10.2.3.4",
            "plain.test",
            "x.dot.test",
            "a.corp.example.",
            "plain.test.",
        ] {
            assert!(bypasses(&list, host), "{host}");
        }
        assert!(bypasses(&parse_bypass("rooted.test."), "rooted.test"));
        for host in ["example.com", "11.0.0.1", "notplain.test"] {
            assert!(!bypasses(&list, host), "{host}");
        }
    }

    #[test]
    fn the_ways_windows_and_the_settings_page_write_no_proxy_all_match() {
        let list =
            parse_bypass("10.*;192.168.*.*;*-dev.example.com;172.16.0.0/12;fd00::1;example.org");
        let skipped = [
            "10.1.1.1",
            "192.168.3.4",
            "a-dev.example.com",
            "172.20.0.1",
            "[fd00::1]",
            "www.example.org",
        ];
        for host in skipped {
            assert!(bypasses(&list, host), "{host}");
        }
        assert!(!bypasses(&list, "172.32.0.1") && !bypasses(&list, "dev.example.com"));
    }

    #[test]
    fn system_and_script_answers_become_proxy_urls() {
        assert_eq!(
            normalize("127.0.0.1:7890").as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            normalize("http=a:1;https=b:2").as_deref(),
            Some("http://b:2")
        );
        assert_eq!(normalize("socks=c:3").as_deref(), Some("socks5h://c:3"));
        for written in [
            "socks5://d:4",
            "SOCKS5://d:4",
            "Socks://d:4",
            "SOCKS5H://d:4",
        ] {
            assert_eq!(
                normalize(written).as_deref(),
                Some("socks5h://d:4"),
                "{written}"
            );
        }
        assert_eq!(
            normalize("HTTP://Me:Pass@d:4").as_deref(),
            Some("http://Me:Pass@d:4")
        );
        assert_eq!(normalize(""), None);
        assert_eq!(
            first_hop("PROXY p:8080; DIRECT").as_deref(),
            Some("http://p:8080")
        );
        assert_eq!(
            first_hop("SOCKS4 old:1; SOCKS s:2").as_deref(),
            Some("socks5h://s:2")
        );
        assert_eq!(first_hop("DIRECT; PROXY p:1"), None);
        assert_eq!(
            first_hop("p.example:3128;q:1").as_deref(),
            Some("http://p.example:3128")
        );
    }
}

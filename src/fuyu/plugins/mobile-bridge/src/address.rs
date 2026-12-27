use std::net::Ipv4Addr;

use fuyu_system_net::lan::{Announce, Card};
use serde::Serialize;

use crate::pairing::Endpoints;
use crate::state::Listen;
use crate::wire::cut;

pub const SERVICE: &str = "_fuyu-remote._tcp";

const MAX_LAN: usize = 4;
const MAX_TAILSCALE: usize = 2;
const MAX_WAKE: usize = 4;
const SKIPPED: [&str; 11] = ["lo", "docker", "br-", "veth", "vmnet", "vboxnet", "utun", "awdl", "llw", "bridge", "virbr"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Wake {
    pub mac: String,
    pub broadcast: String,
}

pub fn plain_source(address: &str) -> String {
    let lower = address.trim().to_ascii_lowercase();
    let short = lower.strip_prefix("::ffff:").unwrap_or(&lower);
    short.split('%').next().unwrap_or_default().to_owned()
}

pub fn is_tailscale(address: &str) -> bool {
    let plain = plain_source(address);
    match plain.parse::<Ipv4Addr>() {
        Ok(address) => address.octets()[0] == 100 && (64..=127).contains(&address.octets()[1]),
        Err(_) => plain.starts_with("fd7a:115c:a1e0:"),
    }
}

fn private(address: &str) -> Option<Ipv4Addr> {
    address.parse::<Ipv4Addr>().ok().filter(Ipv4Addr::is_private)
}

fn usable(card: &Card) -> Option<Ipv4Addr> {
    let name = card.name.to_ascii_lowercase();
    if card.internal || SKIPPED.iter().any(|skipped| name.starts_with(skipped)) {
        return None;
    }
    private(&card.address)
}

fn push(list: &mut Vec<String>, most: usize, url: String) {
    if list.len() < most && !list.contains(&url) {
        list.push(url);
    }
}

pub fn endpoints(cards: &[Card], port: u16) -> Endpoints {
    let mut found = Endpoints::default();
    for card in cards.iter().filter(|card| !card.internal) {
        let url = format!("ws://{}:{port}/ws", card.address);
        if card.address.parse::<Ipv4Addr>().is_ok() && is_tailscale(&card.address) {
            push(&mut found.tailscale, MAX_TAILSCALE, url);
        } else if usable(card).is_some() {
            push(&mut found.lan, MAX_LAN, url);
        }
    }
    found
}

fn mac(text: &str) -> Option<String> {
    let clean = text.trim().replace('-', ":").to_ascii_uppercase();
    let parts: Vec<&str> = clean.split(':').collect();
    let whole = parts.len() == 6 && parts.iter().all(|part| part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_hexdigit()));
    (whole && clean != "00:00:00:00:00:00" && clean != "FF:FF:FF:FF:FF:FF").then_some(clean)
}

fn broadcast(address: Ipv4Addr, netmask: &str) -> Option<Ipv4Addr> {
    let mask = u32::from(netmask.parse::<Ipv4Addr>().ok()?);
    let host = !mask;
    if mask == 0 || host & host.wrapping_add(1) != 0 {
        return None;
    }
    Some(Ipv4Addr::from(u32::from(address) | host)).filter(Ipv4Addr::is_private)
}

pub fn wake_targets(cards: &[Card]) -> Vec<Wake> {
    let mut found: Vec<Wake> = Vec::new();
    for card in cards {
        let Some(address) = usable(card) else { continue };
        let Some((mac, broadcast)) = mac(&card.mac).zip(broadcast(address, &card.netmask)) else { continue };
        let wake = Wake { mac, broadcast: broadcast.to_string() };
        if found.len() < MAX_WAKE && !found.contains(&wake) {
            found.push(wake);
        }
    }
    found
}

pub fn announce(desktop: &str, name: &str, public: &str, listen: Listen) -> Announce {
    let clean: String = name.chars().filter(|letter| *letter >= ' ').collect();
    let moved = if listen.port == listen.wanted { String::new() } else { format!(" ({})", listen.port) };
    let name = cut(&clean, 64 - moved.len()) + &moved;
    let txt = vec!["v=1".to_owned(), format!("id={desktop}"), format!("n={name}"), format!("pk={public}")];
    let own: String = desktop.chars().take(40).collect();
    Announce::new().with_service(SERVICE.to_owned()).with_name(format!("{own}-n")).with_port(listen.port).with_txt(txt)
}

pub fn is_relay_url(url: &str) -> bool {
    let rest = url.strip_prefix("wss://").or_else(|| url.strip_prefix("ws://"));
    let Some(rest) = rest.filter(|_| url.len() <= 512) else { return false };
    let host = rest.split(['/', '#']).next().unwrap_or_default();
    !host.is_empty() && !host.contains('@') && !rest.contains('?') && !rest.contains(|letter: char| letter.is_whitespace() || letter.is_control())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, address: &str) -> Card {
        Card::new().with_name(name.into()).with_address(address.into()).with_netmask("255.255.255.0".into()).with_mac("0a-1b-2c-3d-4e-5f".into()).with_internal(false)
    }

    #[test]
    fn only_real_cards_of_the_home_network_are_offered() {
        let cards = [
            card("Ethernet", "192.168.1.5"),
            card("vEthernet", "172.20.0.1"),
            card("docker0", "172.17.0.1"),
            card("utun4", "10.9.0.2"),
            card("Tailscale", "100.101.2.3"),
            card("Wi-Fi", "8.8.8.8"),
            card("Loopback", "10.0.0.1").with_internal(true),
        ];
        let found = endpoints(&cards, 47821);
        assert_eq!(found.lan, ["ws://192.168.1.5:47821/ws"]);
        assert_eq!(found.tailscale, ["ws://100.101.2.3:47821/ws"]);
        let many: Vec<Card> = (1..9).map(|n| card("Ethernet", &format!("10.0.0.{n}"))).collect();
        assert_eq!(endpoints(&many, 1).lan.len(), 4);
    }

    #[test]
    fn a_wake_target_needs_a_card_address_and_a_whole_mask() {
        let good = card("Ethernet", "192.168.1.5");
        assert_eq!(wake_targets(&[good.clone(), good.clone()]), [Wake { mac: "0A:1B:2C:3D:4E:5F".into(), broadcast: "192.168.1.255".into() }]);
        let odd = [
            good.clone().with_mac("00:00:00:00:00:00".into()),
            good.clone().with_netmask("255.0.255.0".into()),
            good.with_netmask("0.0.0.0".into()),
        ];
        assert!(wake_targets(&odd).is_empty());
    }

    #[test]
    fn the_kind_of_a_link_is_told_from_its_address() {
        assert!(is_tailscale("::ffff:100.64.0.1") && is_tailscale("fd7a:115c:a1e0::1") && is_tailscale("100.127.0.1"));
        assert!(!is_tailscale("100.128.0.1") && !is_tailscale("192.168.1.2") && !is_tailscale("::1"));
        assert_eq!(plain_source(" ::FFFF:192.168.1.2%eth0 "), "192.168.1.2");
    }

    #[test]
    fn a_relay_address_is_a_plain_websocket_address() {
        assert!(is_relay_url("wss://relay.example/ws") && is_relay_url("ws://127.0.0.1:9000"));
        for bad in ["https://relay.example", "wss://", "wss://u:p@relay.example", "wss://relay.example/ws?a=1", "wss://a b"] {
            assert!(!is_relay_url(bad), "{bad}");
        }
        assert!(!is_relay_url(&format!("wss://{}", "a".repeat(512))));
    }
}

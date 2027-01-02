use std::net::Ipv4Addr;

use fuyu_system_net::lan::Card;

const SKIPPED: [&str; 11] = [
    "lo", "docker", "br-", "veth", "vmnet", "vboxnet", "utun", "awdl", "llw", "bridge", "virbr",
];
const VIRTUAL: [&str; 12] = [
    "vmware",
    "virtualbox",
    "vbox",
    "vethernet",
    "hyper-v",
    "wsl",
    "docker",
    "tailscale",
    "zerotier",
    "wireguard",
    "wintun",
    "tap-windows",
];
const MOST: usize = 4;

pub fn is_virtual(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    VIRTUAL.iter().any(|word| lower.contains(word))
}

#[cfg(any(windows, test))]
pub fn is_tailscale(address: Ipv4Addr) -> bool {
    address.octets()[0] == 100 && (64..=127).contains(&address.octets()[1])
}

#[cfg(any(windows, test))]
pub fn keep_windows_card(
    internal: bool,
    physical: bool,
    name: &str,
    description: &str,
    address: Ipv4Addr,
) -> bool {
    if internal {
        return true;
    }
    let tailscale = is_tailscale(address)
        && [name, description].iter().any(|text| {
            let lower = text.to_ascii_lowercase();
            lower.contains("tailscale") || lower.contains("wintun")
        });
    tailscale || (physical && !is_virtual(name) && !is_virtual(description))
}

pub struct Found {
    pub name: String,
    pub address: Ipv4Addr,
    pub netmask: Ipv4Addr,
    pub mac: Vec<u8>,
    pub internal: bool,
}

pub fn card(found: Found) -> Card {
    let mac: Vec<String> = found.mac.iter().map(|byte| format!("{byte:02x}")).collect();
    Card::new()
        .with_name(found.name)
        .with_address(found.address.to_string())
        .with_netmask(found.netmask.to_string())
        .with_mac(mac.join(":"))
        .with_internal(found.internal)
}

pub fn told_on(cards: &[Card]) -> Vec<Ipv4Addr> {
    let mut found = Vec::new();
    for card in cards.iter().filter(|card| !card.internal) {
        let name = card.name.to_ascii_lowercase();
        let skipped = SKIPPED.iter().any(|skipped| name.starts_with(skipped)) || is_virtual(&name);
        let address = card.address.parse().ok().filter(Ipv4Addr::is_private);
        let Some(address) = address.filter(|_| !skipped) else {
            continue;
        };
        if found.len() < MOST && !found.contains(&address) {
            found.push(address);
        }
    }
    found
}

//! `lan/v1`: this computer on the local network. Which addresses it has, services it announces,
//! and services it discovers on the local network by multicast DNS.
//!
//! What is announced can be read by everyone on the same network. It ends with `quiet`, and when
//! the plugin is turned off. Browsing runs only while `discovered` is watched.

mod fake;

use fuyu_api::service;
use serde::{Deserialize, Serialize};

pub use fake::FakeLan;

/// The service name.
pub const SERVICE: &str = "lan/v1";
/// The most bytes of one [`Announce::txt`] entry.
pub const MAX_TXT: usize = 255;
/// The most entries of [`Announce::txt`].
pub const MAX_ENTRIES: usize = 16;

/// An address of this computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Card {
    /// What the system calls the network card, such as `Wi-Fi` or `en0`.
    pub name: String,
    /// An IPv4 address. A card with several is listed once for each.
    pub address: String,
    /// Such as `255.255.255.0`.
    pub netmask: String,
    /// The hardware address, such as `0a:1b:2c:3d:4e:5f`. Empty when it has none.
    pub mac: String,
    /// It only leads to this computer itself.
    pub internal: bool,
}

impl Card {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Card {
    with_name => name: String,
    with_address => address: String,
    with_netmask => netmask: String,
    with_mac => mac: String,
    with_internal => internal: bool,
});

/// This computer on the network.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Here {
    /// The name of this computer.
    pub host: String,
    /// The cards that are connected.
    pub cards: Vec<Card>,
}

impl Here {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Here { with_host => host: String, with_cards => cards: Vec<Card> });

/// A service others on the network can find.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Announce {
    /// Such as `_example._tcp`.
    pub service: String,
    /// Tells this one from others that offer the same: 1 to 63 letters, digits, `-` and `_`.
    pub name: String,
    /// The port it is at.
    pub port: u16,
    /// What else others can read, such as `v=1`.
    pub txt: Vec<String>,
}

impl Announce {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Announce {
    with_service => service: String,
    with_name => name: String,
    with_port => port: u16,
    with_txt => txt: Vec<String>,
});

/// Which multicast DNS service to browse on the local network.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Browse {
    /// Such as `_hap._tcp` or `_http._tcp`.
    pub service: String,
}

impl Browse {
    /// Look for `service`, such as `_hap._tcp`.
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }
}

fuyu_api::setters!(Browse { with_service => service: String });

/// A service instance discovered (or lost) on the local network.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Found {
    /// The instance name, without `.<service>.local`.
    pub name: String,
    /// The target host name, such as `lamp.local`.
    pub host: String,
    /// Resolved IP addresses of the host.
    pub addresses: Vec<String>,
    /// The port it listens on.
    pub port: u16,
    /// Entries from its `TXT` record, such as `v=1`.
    pub txt: Vec<String>,
    /// `true` when the service sent a goodbye packet or its record expired.
    pub gone: bool,
}

impl Found {
    /// An empty record.
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Found {
    with_name => name: String,
    with_host => host: String,
    with_addresses => addresses: Vec<String>,
    with_port => port: u16,
    with_txt => txt: Vec<String>,
    with_gone => gone: bool,
});

service! {
    /// This computer on the local network.
    pub trait Lan as LanV1 = "lan/v1" {
        /// Announces a service in place of the one this plugin announced before. It fails with
        /// `failed` when the network does not let it.
        async fn announce(Announce) -> ();
        /// Announces nothing any more.
        async fn quiet(()) -> ();
        /// The addresses of this computer. A change is told within half a minute.
        state here -> Here;
        /// Multicast DNS services of the requested type discovered on the local network.
        event discovered(Browse) -> Found;
    }
}

#[cfg(test)]
mod tests;

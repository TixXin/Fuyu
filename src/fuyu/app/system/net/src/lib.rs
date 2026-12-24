mod body;
mod client;
mod guard;
mod proxy;
mod receive;
mod service;

pub use body::{DataFolder, Sources};
pub use client::Net;
pub use guard::{Hosts, Local, Reach};
pub use proxy::{OsProxy, PacSource, ProxySettings, SystemSource};
pub use service::NetService;

#[cfg(test)]
mod tests;

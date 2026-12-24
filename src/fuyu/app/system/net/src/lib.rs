mod body;
mod client;
pub mod http_server;
mod proxy;
mod receive;
mod service;

pub use body::{DataFolder, Sources};
pub use client::Net;
pub use proxy::{OsProxy, PacSource, ProxySettings, SystemSource};
pub use service::NetService;

#[cfg(test)]
mod tests;

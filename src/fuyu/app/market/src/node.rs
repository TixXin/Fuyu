use std::path::Path;

use app_system_net::Net;

use crate::program::Kind;
pub use crate::program::{Failure, Package, Phase, Program, Progress, Runtime as NodeRuntime, State, Usage};

const SOURCES: [&str; 3] = [
    "https://nodejs.org/dist",
    "https://cdn.npmmirror.com/binaries/node",
    "https://mirrors.cloud.tencent.com/nodejs-release",
];

pub(crate) const NODE: Kind = Kind {
    name: "Node",
    stem: "node",
    hidden: ".fuyu-node",
    targets: &["win-x64", "win-arm64", "darwin-x64", "darwin-arm64"],
    most: 200 << 20,
    redirects: false,
    protocol: None,
    tag: "v",
};

pub(crate) fn configured(
    data: &Path,
    net: Net,
    usage: impl Fn() -> Usage + Send + Sync + 'static,
    local: Option<(&str, &str)>,
) -> Result<NodeRuntime, Failure> {
    let (table, sources) = match local {
        Some((table, server)) => (table, vec![server.to_owned()]),
        None => (include_str!("node/pins.json"), SOURCES.map(String::from).into()),
    };
    NodeRuntime::configured(&NODE, data, net, usage, table, sources)
}

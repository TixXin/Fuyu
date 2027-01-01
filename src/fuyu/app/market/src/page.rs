use std::path::Path;

use app_system_net::Net;
use serde::Deserialize;
use serde_json::value::RawValue;

use crate::{
    market::MIRRORS,
    program::{Failure, Kind, Runtime, Usage},
};

const PROTOCOL: u32 = 1;
const RELEASES: &str = "https://github.com/TixXin/fuyu/releases/download";
const THIS_MACHINE: &str = "http://127.0.0.1:";

pub(crate) const PAGE: Kind = Kind {
    name: "the page program",
    stem: "fuyu-page",
    hidden: ".fuyu-page",
    targets: &["win-x64", "darwin-arm64"],
    most: 64 << 20,
    tag: "next-page-v",
    redirects: true,
    protocol: Some(PROTOCOL),
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    server: String,
    table: Box<RawValue>,
}

impl Trial {
    pub fn read(file: &[u8]) -> Result<Self, String> {
        let trial: Self = serde_json::from_slice(file).map_err(|error| error.to_string())?;
        let port = trial.server.strip_prefix(THIS_MACHINE).and_then(|port| port.parse::<u16>().ok());
        port.map(|_| trial).ok_or_else(|| format!("a trial page program only comes from {THIS_MACHINE}<port>"))
    }
}

fn sources() -> Vec<String> {
    std::iter::once(RELEASES.to_owned()).chain(MIRRORS.iter().map(|mirror| format!("{mirror}{RELEASES}"))).collect()
}

pub fn open(
    data: &Path,
    net: Net,
    usage: impl Fn() -> Usage + Send + Sync + 'static,
    trial: Option<Trial>,
) -> Result<Option<Runtime>, Failure> {
    let released = include_str!("page/pins.json");
    let (table, sources) = match &trial {
        Some(trial) => (trial.table.get(), vec![trial.server.clone()]),
        None if released.trim() == "[]" => return Ok(None),
        None => (released, sources()),
    };
    match Runtime::configured(&PAGE, data, net, usage, table, sources) {
        Err(Failure::Unsupported) => Ok(None),
        opened => opened.map(Some),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trial_only_comes_from_this_machine() {
        let trial = |server: &str| Trial::read(serde_json::json!({ "server": server, "table": [] }).to_string().as_bytes());
        assert!(trial("http://127.0.0.1:8123").is_ok());
        for server in ["http://127.0.0.1", "http://127.0.0.1:1/x", "http://127.0.0.1:80@example.com", "https://example.com"] {
            assert!(trial(server).is_err(), "{server}");
        }
    }

    #[test]
    fn the_program_comes_from_its_own_release_and_the_usual_mirrors() {
        let sources = sources();
        assert_eq!(sources[0], RELEASES);
        assert_eq!(sources.len(), MIRRORS.len() + 1);
        assert!(sources[1..].iter().all(|source| source.ends_with(&format!("/{RELEASES}"))));
    }

    #[test]
    fn what_is_listed_in_this_build_can_be_used_by_it() {
        let table = include_str!("page/pins.json");
        if table.trim() != "[]" {
            for (os, arch) in [("windows", "x86_64"), ("macos", "aarch64")] {
                assert!(crate::program::listed(&PAGE, table, os, arch).is_ok(), "{os}");
            }
        }
    }
}

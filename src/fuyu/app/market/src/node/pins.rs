use semver::Version;
use serde::Deserialize;

use super::Failure;

pub(super) const MOST: u64 = 200 << 20;
pub(super) const SOURCES: [&str; 3] = [
    "https://nodejs.org/dist",
    "https://cdn.npmmirror.com/binaries/node",
    "https://mirrors.cloud.tencent.com/nodejs-release",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Release {
    version: String,
    protocol: u32,
    packages: Vec<Archive>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Archive {
    target: String,
    size: u64,
    sha256: String,
    program_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub version: String,
    pub protocol: u32,
    pub target: &'static str,
    pub file: String,
    pub size: u64,
    pub sha256: String,
    pub program_sha256: String,
}

impl Package {
    pub(super) fn folder(&self) -> String {
        format!("node-v{}-{}", self.version, self.target)
    }

    pub(super) fn windows(&self) -> bool {
        self.target.starts_with("win-")
    }

    pub(super) fn executable(&self) -> &'static str {
        if self.windows() { "node.exe" } else { "bin/node" }
    }

    pub(super) fn member(&self) -> String {
        format!("{}/{}", self.folder(), self.executable())
    }
}

fn digest(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        && text.bytes().any(|c| c != b'0')
}

pub(super) fn for_platform(table: &str, os: &str, arch: &str) -> Result<Vec<Package>, Failure> {
    let target = match (os, arch) {
        ("windows", "x86_64") => "win-x64",
        ("windows", "aarch64") => "win-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("macos", "aarch64") => "darwin-arm64",
        _ => return Err(Failure::Unsupported),
    };
    let releases: Vec<Release> = serde_json::from_str(table).map_err(|_| Failure::InvalidTable)?;
    let mut pins = Vec::new();
    let mut previous = None;
    for Release { version, protocol, packages } in releases {
        let parsed = Version::parse(&version).map_err(|_| Failure::InvalidTable)?;
        if !parsed.pre.is_empty() || !parsed.build.is_empty() || protocol == 0
            || previous.is_some_and(|newer| newer <= parsed)
        {
            return Err(Failure::InvalidTable);
        }
        previous = Some(parsed);
        let mut matches = packages.into_iter().filter(|package| package.target == target);
        let archive = matches.next().ok_or(Failure::InvalidTable)?;
        if matches.next().is_some() || archive.size > MOST {
            return Err(Failure::InvalidTable);
        }
        let extension = if os == "windows" { "zip" } else { "tar.xz" };
        let file = format!("node-v{version}-{target}.{extension}");
        if archive.size == 0 || !digest(&archive.sha256) || !digest(&archive.program_sha256) {
            return Err(Failure::Unpinned(file));
        }
        pins.push(Package {
            version, protocol, target, file, size: archive.size,
            sha256: archive.sha256, program_sha256: archive.program_sha256,
        });
    }
    if pins.is_empty() {
        return Err(Failure::InvalidTable);
    }
    Ok(pins)
}

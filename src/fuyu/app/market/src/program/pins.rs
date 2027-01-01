use semver::Version;
use serde::Deserialize;

use super::Failure;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Kind {
    pub name: &'static str,
    pub stem: &'static str,
    pub hidden: &'static str,
    pub targets: &'static [&'static str],
    pub most: u64,
    pub redirects: bool,
    pub protocol: Option<u32>,
    pub tag: &'static str,
}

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
    pub(crate) kind: &'static Kind,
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
        format!("{}-v{}-{}", self.kind.stem, self.version, self.target)
    }

    pub(super) fn windows(&self) -> bool {
        self.target.starts_with("win-")
    }

    pub(super) fn executable(&self) -> String {
        executable(self.kind.stem, self.target)
    }

    pub(super) fn member(&self) -> String {
        format!("{}/{}", self.folder(), self.executable())
    }
}

pub(super) fn executable(stem: &str, target: &str) -> String {
    if target.starts_with("win-") { format!("{stem}.exe") } else { format!("bin/{stem}") }
}

fn digest(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        && text.bytes().any(|c| c != b'0')
}

pub(crate) fn for_platform(kind: &'static Kind, table: &str, os: &str, arch: &str) -> Result<Vec<Package>, Failure> {
    let target = match (os, arch) {
        ("windows", "x86_64") => "win-x64",
        ("windows", "aarch64") => "win-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("macos", "aarch64") => "darwin-arm64",
        _ => return Err(Failure::Unsupported),
    };
    if !kind.targets.contains(&target) {
        return Err(Failure::Unsupported);
    }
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
        if kind.protocol.is_some_and(|spoken| spoken != protocol) {
            continue;
        }
        let mut matches = packages.into_iter().filter(|package| package.target == target);
        let archive = matches.next().ok_or(Failure::InvalidTable)?;
        if matches.next().is_some() || archive.size > kind.most {
            return Err(Failure::InvalidTable);
        }
        let extension = if os == "windows" { "zip" } else { "tar.xz" };
        let file = format!("{}-v{version}-{target}.{extension}", kind.stem);
        if archive.size == 0 || !digest(&archive.sha256) || !digest(&archive.program_sha256) {
            return Err(Failure::Unpinned(file));
        }
        pins.push(Package {
            kind, version, protocol, target, file, size: archive.size,
            sha256: archive.sha256, program_sha256: archive.program_sha256,
        });
    }
    if pins.is_empty() {
        return Err(Failure::InvalidTable);
    }
    Ok(pins)
}

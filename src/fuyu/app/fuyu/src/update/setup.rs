use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};

use app_market::update::{Channel, Endpoints};
use serde::Deserialize;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const RELEASED: bool = option_env!("FUYU_RELEASE_NAME").is_some();
const TRIAL: &str = "FUYU_NEXT_UPDATE";
const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDc0NjAzNzhCNUVGQTEzNTIKUldSU0UvcGVpemRnZE4wS3NHdzQ1eGFPY0lBNjRnNDAvUnFmNG82b3Zld2o3TFlqdFpLRnpRUzMK";
const SITE: &str = "https://fuyu.tix.xin/api/update";
const HUB: &str = "https://github.com/TixXin/fuyu/releases";
const MIRRORS: [&str; 2] = ["https://gh-proxy.org/", "https://gh-proxy.com/"];
const FIRST: Duration = Duration::from_secs(20);
const SETTLED: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    pub endpoints: Endpoints,
    pub key: String,
    pub channel: Channel,
    pub portable: bool,
    pub install: PathBuf,
    pub program: String,
    pub work: PathBuf,
    pub first: Duration,
    pub settled: Duration,
}

#[derive(Deserialize)]
#[serde(default)]
struct Trial {
    key: String,
    stable: Vec<String>,
    beta: Vec<String>,
    first_ms: u64,
    settled_ms: u64,
}

impl Default for Trial {
    fn default() -> Self {
        Self { key: String::new(), stable: Vec::new(), beta: Vec::new(), first_ms: 20_000, settled_ms: 30_000 }
    }
}

fn official() -> Endpoints {
    Endpoints {
        stable: vec![format!("{SITE}/stable/latest.json"), format!("{HUB}/latest/download/latest.json")],
        beta: vec![format!("{SITE}/beta/latest.json"), format!("{HUB}/download/beta-channel/latest.json")],
        mirrors: MIRRORS.map(str::to_owned).to_vec(),
    }
}

pub fn channel(chosen: Option<&str>, version: &str) -> Channel {
    match chosen {
        Some(chosen) if chosen.contains("beta") => Channel::Beta,
        Some(chosen) if chosen.contains("stable") => Channel::Stable,
        _ if version.contains('-') => Channel::Beta,
        _ => Channel::Stable,
    }
}

impl Setup {
    pub fn of(program: &Path, work: &Path, chosen: Option<&str>) -> Option<Self> {
        Self::read(RELEASED, |name| std::env::var_os(name), program, work, chosen)
    }

    fn read(
        released: bool,
        read: impl Fn(&str) -> Option<OsString>,
        program: &Path,
        work: &Path,
        chosen: Option<&str>,
    ) -> Option<Self> {
        if cfg!(not(windows)) {
            return None;
        }
        let (install, name) = (program.parent()?, program.file_name()?.to_str()?);
        let mut setup = Self {
            endpoints: official(),
            key: KEY.to_owned(),
            channel: channel(chosen, VERSION),
            portable: install.join(app_kernel::home::PORTABLE).is_file(),
            install: install.to_owned(),
            program: name.to_owned(),
            work: work.to_owned(),
            first: FIRST,
            settled: SETTLED,
        };
        if released {
            return Some(setup);
        }
        let trial: Trial = serde_json::from_slice(&std::fs::read(read(TRIAL)?).ok()?).ok()?;
        setup.endpoints = Endpoints { stable: trial.stable, beta: trial.beta, mirrors: Vec::new() };
        setup.key = trial.key;
        setup.first = Duration::from_millis(trial.first_ms);
        setup.settled = Duration::from_millis(trial.settled_ms);
        Some(setup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn only_a_release_updates_itself_and_a_trial_only_when_told_where_from() {
        let folder = tempfile::tempdir().unwrap();
        let (program, data) = (folder.path().join("fuyu.exe"), folder.path().join("data"));
        let released = Setup::read(true, |_| None, &program, &data, None).unwrap();
        assert_eq!((released.key.as_str(), released.portable, released.endpoints.stable.len()), (KEY, false, 2));
        assert_eq!(Setup::read(false, |_| None, &program, &data, None), None);
        let told = folder.path().join("trial.json");
        std::fs::write(&told, r#"{"key":"k","stable":["http://127.0.0.1:1/a"],"first_ms":5}"#).unwrap();
        std::fs::write(folder.path().join(app_kernel::home::PORTABLE), "").unwrap();
        let trial = Setup::read(false, |_| Some(told.clone().into()), &program, &data, None).unwrap();
        assert_eq!((trial.key.as_str(), trial.portable, trial.first, trial.endpoints.mirrors.len()), ("k", true, Duration::from_millis(5), 0));
        let ignored = Setup::read(true, |_| Some(told.clone().into()), &program, &data, None).unwrap();
        assert_eq!(ignored.key, KEY);
    }

    #[test]
    fn a_channel_that_was_chosen_wins_and_a_beta_build_takes_betas() {
        assert_eq!(channel(Some("beta"), "1.0.0"), Channel::Beta);
        assert_eq!(channel(Some("\"stable\""), "1.0.0-beta.1"), Channel::Stable);
        assert_eq!(channel(None, "1.0.0-beta.1"), Channel::Beta);
        assert_eq!(channel(None, "1.0.0"), Channel::Stable);
    }
}

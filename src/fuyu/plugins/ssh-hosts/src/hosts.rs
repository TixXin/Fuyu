use fuyu_plugin::Env;
use serde::{Deserialize, Serialize};

pub const MAX_ENABLED: usize = 8;
pub const MAX_CUSTOM: usize = 16;
pub const MAX_ALIAS_LEN: usize = 64;
pub const MAX_ADDRESS_LEN: usize = 253;
pub const MAX_USER_LEN: usize = 32;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CustomHost {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    pub host: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SshTarget {
    pub destination: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostProblem {
    InvalidHost(String),
    TooManyEnabled(usize),
    InvalidAddress(String),
    InvalidName(String),
    InvalidUser(String),
    InvalidPort,
    TooManyCustom(usize),
}

impl HostProblem {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidHost(_) => "remoteHosts.host",
            Self::TooManyEnabled(_) => "remoteHosts.tooMany",
            Self::InvalidAddress(_) => "remoteHosts.address",
            Self::InvalidName(_) => "remoteHosts.name",
            Self::InvalidUser(_) => "remoteHosts.user",
            Self::InvalidPort => "remoteHosts.port",
            Self::TooManyCustom(_) => "remoteHosts.tooManyCustom",
        }
    }

    pub fn words(&self, env: &Env) -> String {
        match self {
            Self::InvalidHost(host) => env.tf("error.host", &[("host", host)]),
            Self::TooManyEnabled(max) => env.tf("error.tooMany", &[("max", max)]),
            Self::InvalidAddress(host) => env.tf("error.address", &[("host", host)]),
            Self::InvalidName(name) => env.tf("error.name", &[("name", name)]),
            Self::InvalidUser(user) => env.tf("error.user", &[("user", user)]),
            Self::InvalidPort => env.t("error.port").to_owned(),
            Self::TooManyCustom(max) => env.tf("error.tooManyCustom", &[("max", max)]),
        }
    }
}

pub fn is_valid_alias(alias: &str) -> bool {
    (1..=MAX_ALIAS_LEN).contains(&alias.len())
        && !alias.starts_with('-')
        && !alias.chars().all(|ch| ch == '.')
        && alias.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '@'))
}

pub fn is_valid_address(host: &str) -> bool {
    (1..=MAX_ADDRESS_LEN).contains(&host.len())
        && !host.starts_with('-')
        && host.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | ':'))
}

pub fn is_valid_user(user: &str) -> bool {
    (1..=MAX_USER_LEN).contains(&user.len())
        && !user.starts_with('-')
        && user.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
}

pub fn validate_custom(draft: &CustomHost) -> Result<CustomHost, HostProblem> {
    let host = draft.host.trim().to_owned();
    if !is_valid_address(&host) {
        return Err(HostProblem::InvalidAddress(host));
    }
    let name = match draft.name.trim() {
        "" => host.clone(),
        written => written.to_owned(),
    };
    if !is_valid_alias(&name) {
        return Err(HostProblem::InvalidName(name));
    }
    let user = draft.user.as_deref().map(str::trim).filter(|user| !user.is_empty());
    if let Some(bad) = user.filter(|user| !is_valid_user(user)) {
        return Err(HostProblem::InvalidUser(bad.to_owned()));
    }
    if draft.port == Some(0) {
        return Err(HostProblem::InvalidPort);
    }
    Ok(CustomHost {
        name,
        user: user.map(str::to_owned),
        host,
        port: draft.port,
    })
}

pub fn format_custom_address(custom: &CustomHost) -> String {
    let user = custom.user.as_deref().map_or_else(String::new, |user| format!("{user}@"));
    let host = if custom.host.contains(':') {
        format!("[{}]", custom.host)
    } else {
        custom.host.clone()
    };
    let port = custom.port.map_or_else(String::new, |port| format!(":{port}"));
    format!("{user}{host}{port}")
}

pub fn parse_optional_port(raw: &str) -> Result<Option<u16>, HostProblem> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(HostProblem::InvalidPort);
    }
    let port: u16 = trimmed.parse().map_err(|_| HostProblem::InvalidPort)?;
    if port == 0 {
        return Err(HostProblem::InvalidPort);
    }
    Ok(Some(port))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HostBook {
    pub enabled: Vec<String>,
    pub custom: Vec<CustomHost>,
}

impl HostBook {
    pub fn tidy(&mut self) {
        let mut clean_custom = Vec::new();
        for item in std::mem::take(&mut self.custom) {
            if let Ok(checked) = validate_custom(&item)
                && !clean_custom.iter().any(|known: &CustomHost| known.name == checked.name)
                && clean_custom.len() < MAX_CUSTOM
            {
                clean_custom.push(checked);
            }
        }
        self.custom = clean_custom;

        let mut clean_enabled = Vec::new();
        for name in std::mem::take(&mut self.enabled) {
            let trimmed = name.trim();
            if is_valid_alias(trimmed)
                && !clean_enabled.iter().any(|known: &String| known == trimmed)
                && clean_enabled.len() < MAX_ENABLED
            {
                clean_enabled.push(trimmed.to_owned());
            }
        }
        self.enabled = clean_enabled;
    }

    pub fn is_enabled(&self, host: &str) -> bool {
        self.enabled.iter().any(|known| known == host)
    }

    pub fn custom_of(&self, name: &str) -> Option<&CustomHost> {
        self.custom.iter().find(|item| item.name == name)
    }

    pub fn set_enabled(&mut self, hosts: &[String]) -> Result<(), HostProblem> {
        let mut next = Vec::new();
        for raw in hosts {
            let trimmed = raw.trim();
            if !is_valid_alias(trimmed) {
                return Err(HostProblem::InvalidHost(trimmed.to_owned()));
            }
            if !next.iter().any(|known| known == trimmed) {
                next.push(trimmed.to_owned());
            }
        }
        if next.len() > MAX_ENABLED {
            return Err(HostProblem::TooManyEnabled(MAX_ENABLED));
        }
        self.enabled = next;
        Ok(())
    }

    pub fn toggle_enabled(&mut self, host: &str, on: bool) -> Result<(), HostProblem> {
        let trimmed = host.trim();
        if !is_valid_alias(trimmed) {
            return Err(HostProblem::InvalidHost(trimmed.to_owned()));
        }
        if !on {
            self.enabled.retain(|known| known != trimmed);
            return Ok(());
        }
        if self.is_enabled(trimmed) {
            return Ok(());
        }
        if self.enabled.len() >= MAX_ENABLED {
            return Err(HostProblem::TooManyEnabled(MAX_ENABLED));
        }
        self.enabled.push(trimmed.to_owned());
        Ok(())
    }

    pub fn add_custom(&mut self, draft: &CustomHost) -> Result<String, HostProblem> {
        let checked = validate_custom(draft)?;
        let name = checked.name.clone();
        match self.custom.iter().position(|known| known.name == name) {
            Some(at) => self.custom[at] = checked,
            None if self.custom.len() >= MAX_CUSTOM => {
                return Err(HostProblem::TooManyCustom(MAX_CUSTOM));
            }
            None => self.custom.push(checked),
        }
        if !self.is_enabled(&name) && self.enabled.len() < MAX_ENABLED {
            self.enabled.push(name.clone());
        }
        Ok(name)
    }

    pub fn remove_custom(&mut self, name: &str) -> bool {
        let before = self.custom.len();
        self.custom.retain(|item| item.name != name);
        self.enabled.retain(|item| item != name);
        self.custom.len() != before
    }

    pub fn target(&self, name: &str) -> SshTarget {
        match self.custom_of(name) {
            Some(custom) => SshTarget {
                destination: match &custom.user {
                    Some(user) => format!("{user}@{}", custom.host),
                    None => custom.host.clone(),
                },
                port: custom.port,
            },
            None => SshTarget {
                destination: name.to_owned(),
                port: None,
            },
        }
    }

    pub fn chosen_targets(&self) -> Vec<(String, SshTarget)> {
        self.enabled
            .iter()
            .map(|name| (name.clone(), self.target(name)))
            .collect()
    }

    pub fn all_names(&self, config_hosts: &[String], tunnel_hosts: &[String]) -> Vec<String> {
        let mut names = Vec::new();
        let all = config_hosts
            .iter()
            .map(String::as_str)
            .chain(self.custom.iter().map(|item| item.name.as_str()))
            .chain(self.enabled.iter().map(String::as_str))
            .chain(tunnel_hosts.iter().map(String::as_str));
        for name in all {
            if is_valid_alias(name) && !names.iter().any(|known| known == name) {
                names.push(name.to_owned());
            }
        }
        names
    }
}

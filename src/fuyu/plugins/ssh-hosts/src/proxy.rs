use std::collections::BTreeMap;

use fuyu_plugin::Env;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::Read;
use fuyu_system_machine::process::{Pid, Run};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::services::{Disk, ProxyNet, Runner};

pub const CLASH_VERGE_PORT: u16 = 7897;
pub const V2RAYN_PORT: u16 = 10_808;
pub const WATCH_PROXY_MS: u64 = 15_000;
const CLASH_VERGE_FOLDER: &str = "io.github.clash-verge-rev.clash-verge-rev";
const PROBE_URL: &str = "https://example.com";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProxyChoice {
    #[default]
    Auto,
    ClashVerge,
    V2rayN,
    Custom(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProxySource {
    ClashVerge,
    V2rayN,
    SystemProxy,
    ClashVergeDefault,
    V2rayNDefault,
    Custom,
}

impl ProxySource {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::ClashVerge => "proxy.fromClashVerge",
            Self::V2rayN => "proxy.fromV2rayN",
            Self::SystemProxy => "proxy.fromSystemProxy",
            Self::ClashVergeDefault => "proxy.fromClashVergeDefault",
            Self::V2rayNDefault => "proxy.fromV2rayNDefault",
            Self::Custom => "proxy.fromCustom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalProxy {
    pub port: u16,
    pub found: ProxySource,
    pub listening: bool,
}

pub fn choice_from_map(settings: &Map<String, Value>) -> Result<ProxyChoice, String> {
    match settings.get("localProxy").and_then(Value::as_str) {
        Some("clash-verge") => Ok(ProxyChoice::ClashVerge),
        Some("v2rayn") => Ok(ProxyChoice::V2rayN),
        Some("custom") => match settings.get("customPort") {
            None => Ok(ProxyChoice::Custom(CLASH_VERGE_PORT)),
            Some(value) => value
                .as_u64()
                .and_then(|port| u16::try_from(port).ok())
                .filter(|&port| port > 0)
                .map(ProxyChoice::Custom)
                .ok_or_else(|| "The local proxy port must be a whole number from 1 to 65535".to_owned()),
        },
        _ => Ok(ProxyChoice::Auto),
    }
}

pub fn choice_from_env(env: &Env) -> ProxyChoice {
    choice_with_adopted(env, &BTreeMap::new())
}

pub fn choice_with_adopted(env: &Env, adopted: &BTreeMap<String, Value>) -> ProxyChoice {
    let raw = adopted
        .get("localProxy")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| env.setting::<String>("localProxy"));
    match raw.as_str() {
        "clash-verge" => ProxyChoice::ClashVerge,
        "v2rayn" => ProxyChoice::V2rayN,
        "custom" => {
            let port = adopted
                .get("customPort")
                .and_then(Value::as_i64)
                .unwrap_or_else(|| env.setting::<i64>("customPort"));
            let port = u16::try_from(port)
                .ok()
                .filter(|&port| port > 0)
                .unwrap_or(CLASH_VERGE_PORT);
            ProxyChoice::Custom(port)
        }
        _ => ProxyChoice::Auto,
    }
}

pub fn pick(
    candidates: &[(u16, ProxySource)],
    mut listening: impl FnMut(u16) -> bool,
    current: Option<LocalProxy>,
) -> LocalProxy {
    let mut tried_down: Vec<u16> = Vec::new();
    for &(port, found) in candidates {
        if tried_down.contains(&port) {
            continue;
        }
        if listening(port) {
            return LocalProxy {
                port,
                found,
                listening: true,
            };
        }
        tried_down.push(port);
    }
    let (port, found) = current
        .filter(|known| known.listening)
        .map(|known| (known.port, known.found))
        .filter(|pair| candidates.contains(pair))
        .or_else(|| candidates.first().copied())
        .unwrap_or((CLASH_VERGE_PORT, ProxySource::ClashVergeDefault));
    LocalProxy {
        port,
        found,
        listening: false,
    }
}

pub fn yaml_port(text: &str, key: &str) -> Option<u16> {
    text.trim_start_matches('\u{feff}').lines().find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix(':')?;
        let cleaned = value
            .split('#')
            .next()?
            .trim()
            .trim_matches(|ch| ch == '\'' || ch == '"');
        cleaned.parse().ok().filter(|&port| port > 0)
    })
}

pub fn v2rayn_config_port(text: &str) -> Option<u16> {
    let parsed: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let raw = parsed.get("Inbound")?.get(0)?.get("LocalPort")?.as_u64()?;
    u16::try_from(raw).ok().filter(|&port| port > 0)
}

pub fn scutil_http_port(text: &str) -> Option<u16> {
    let lookup = |wanted: &str| {
        text.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            (name.trim() == wanted).then(|| value.trim().to_owned())
        })
    };
    if lookup("HTTPEnable")? != "1" {
        return None;
    }
    loopback_port(&format!("{}:{}", lookup("HTTPProxy")?, lookup("HTTPPort")?))
}

pub fn loopback_port(server: &str) -> Option<u16> {
    let picked = if server.contains('=') {
        server.split(';').find_map(|part| {
            let (scheme, address) = part.split_once('=')?;
            scheme.trim().eq_ignore_ascii_case("http").then_some(address)
        })?
    } else {
        server
    };
    let trimmed = picked.trim();
    let without_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .or_else(|| trimmed.strip_prefix("socks5://"))
        .unwrap_or(trimmed);
    if trimmed.contains("://") && !trimmed.starts_with("http://") {
        return None;
    }
    let (host, port_part) = without_scheme.rsplit_once(':')?;
    let port: u16 = port_part.trim_end_matches('/').parse().ok().filter(|&port| port > 0)?;
    matches!(host, "127.0.0.1" | "localhost").then_some(port)
}

async fn read_small(fs: &dyn Disk, path: String) -> Option<String> {
    let request = Read {
        path,
        offset: 0,
        length: Some(512 << 10),
        blob: false,
    };
    let contents = fs.read(Caller::default(), request).await.ok()?;
    match contents.content {
        Content::Text(text) => Some(text),
        Content::Bytes(bytes) => String::from_utf8(bytes.0).ok(),
        Content::Blob(_) => None,
    }
}

async fn clash_verge_port(fs: &dyn Disk, config_root: Option<&str>) -> Option<u16> {
    let root = config_root?.trim_end_matches('/');
    let dir = format!("{root}/{CLASH_VERGE_FOLDER}");
    if let Some(text) = read_small(fs, format!("{dir}/clash-verge.yaml")).await
        && let Some(port) = yaml_port(&text, "mixed-port")
    {
        return Some(port);
    }
    let verge = read_small(fs, format!("{dir}/verge.yaml")).await?;
    yaml_port(&verge, "verge_mixed_port")
}

async fn v2rayn_port(fs: &dyn Disk, process: &dyn Runner, config_root: Option<&str>) -> Option<u16> {
    let list = process.list(Caller::default(), ()).await.ok()?;
    let running = list.into_iter().find(|entry| {
        let lower = entry.name.to_ascii_lowercase();
        lower == "v2rayn.exe" || lower == "v2rayn"
    })?;
    let mut folders = Vec::new();
    if let Ok(info) = process.info(Caller::default(), Pid { pid: running.pid }).await
        && let Some(exe) = info.path
    {
        let normalized = exe.replace('\\', "/");
        if let Some((parent, _)) = normalized.rsplit_once('/') {
            folders.push(format!("{parent}/guiConfigs/guiNConfig.json"));
        }
    }
    if let Some(root) = config_root {
        let root = root.trim_end_matches('/');
        folders.push(format!("{root}/v2rayN/guiConfigs/guiNConfig.json"));
    }
    for file in folders {
        if let Some(text) = read_small(fs, file).await
            && let Some(port) = v2rayn_config_port(&text)
        {
            return Some(port);
        }
    }
    None
}

async fn system_proxy_port(net: &dyn ProxyNet, process: &dyn Runner, system: &str) -> Option<u16> {
    if let Ok(Some(proxy)) = net.proxy_for(Caller::default(), PROBE_URL.to_owned()).await
        && let Some(port) = loopback_port(&proxy)
    {
        return Some(port);
    }
    if system == "macos" {
        let run = Run {
            program: "/usr/sbin/scutil".to_owned(),
            args: vec!["--proxy".to_owned()],
            timeout_ms: Some(3_000),
            ..Run::default()
        };
        if let Ok(output) = process.run(Caller::default(), run).await
            && output.code == Some(0)
        {
            return scutil_http_port(&output.stdout);
        }
    }
    None
}

pub async fn detect(
    choice: ProxyChoice,
    current: Option<LocalProxy>,
    system: &str,
    fs: &dyn Disk,
    process: &dyn Runner,
    net: &dyn ProxyNet,
) -> LocalProxy {
    let dirs = fs.known_dirs(Caller::default(), ()).await.unwrap_or_default();
    let config_root = dirs.config.as_deref().or_else(|| {
        if system == "macos" {
            None
        } else {
            dirs.local_data.as_deref()
        }
    });
    let mac_config = if dirs.config.is_none() && system == "macos" {
        dirs.home
            .as_deref()
            .map(|home| format!("{}/Library/Application Support", home.trim_end_matches('/')))
    } else {
        None
    };
    let config_dir = config_root.or(mac_config.as_deref());

    match choice {
        ProxyChoice::Custom(port) => LocalProxy {
            port,
            found: ProxySource::Custom,
            listening: false,
        },
        ProxyChoice::ClashVerge => {
            let (port, found) = clash_verge_port(fs, config_dir).await.map_or(
                (CLASH_VERGE_PORT, ProxySource::ClashVergeDefault),
                |port| (port, ProxySource::ClashVerge),
            );
            LocalProxy {
                port,
                found,
                listening: false,
            }
        }
        ProxyChoice::V2rayN => {
            let (port, found) = v2rayn_port(fs, process, config_dir).await.map_or(
                (V2RAYN_PORT, ProxySource::V2rayNDefault),
                |port| (port, ProxySource::V2rayN),
            );
            LocalProxy {
                port,
                found,
                listening: false,
            }
        }
        ProxyChoice::Auto => {
            let candidates: Vec<(u16, ProxySource)> = [
                clash_verge_port(fs, config_dir)
                    .await
                    .map(|port| (port, ProxySource::ClashVerge)),
                v2rayn_port(fs, process, config_dir)
                    .await
                    .map(|port| (port, ProxySource::V2rayN)),
                system_proxy_port(net, process, system)
                    .await
                    .map(|port| (port, ProxySource::SystemProxy)),
                Some((CLASH_VERGE_PORT, ProxySource::ClashVergeDefault)),
                Some((V2RAYN_PORT, ProxySource::V2rayNDefault)),
            ]
            .into_iter()
            .flatten()
            .collect();
            pick(&candidates, |_| false, current)
        }
    }
}

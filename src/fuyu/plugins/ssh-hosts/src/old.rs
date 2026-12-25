use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_system_base::pieces::{fields, items};
use fuyu_system_base::timer::{Pace, TURN_BYTES, Timer};
use fuyu_system_legacy::Wanted;
use serde_json::Value;

use crate::hosts::{CustomHost, HostBook, MAX_CUSTOM, MAX_ENABLED, is_valid_alias, validate_custom};
use crate::services::{Before, Disk};
use crate::ssh_config::read_text_paced;
use crate::tunnel::{HostTunnel, MAX_TUNNELS, MIN_REMOTE_PORT, TunnelBook};

pub const HOSTS_FILE: &str = "agent-remote-hosts.json";
pub const TUNNELS_FILE: &str = "ssh-tunnels.json";
const PLUGINS_YML: &str = "plugins-v3/plugins.yml";
const SWITCHES_JSON: &str = "plugins-v3/builtin-switches.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OldProblem {
    HostsUnreadable,
    TunnelsUnreadable,
}

impl OldProblem {
    pub fn key(&self) -> &'static str {
        match self {
            Self::HostsUnreadable => "error.hostsUnreadable",
            Self::TunnelsUnreadable => "error.tunnelsUnreadable",
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ImportedOld {
    pub hosts: HostBook,
    pub tunnels: TunnelBook,
    pub settings: BTreeMap<String, Value>,
    pub bytes_read: usize,
}

fn find_field<'a>(parts: &[(String, &'a str)], name: &str) -> Option<&'a str> {
    parts
        .iter()
        .rfind(|(known, _)| known == name)
        .map(|(_, value)| *value)
}

pub async fn parse_hosts_file(raw: &str, pace: &mut Pace) -> Option<HostBook> {
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Some(HostBook::default());
    }
    let top = fields(trimmed, pace).await?;
    let hosts_raw = find_field(&top, "hosts")?;
    let mut enabled = Vec::new();
    for entry in items(hosts_raw, pace).await? {
        let alias: String = serde_json::from_str(entry).ok()?;
        let clean = alias.trim();
        if is_valid_alias(clean)
            && !enabled.iter().any(|known| known == clean)
            && enabled.len() < MAX_ENABLED
        {
            enabled.push(clean.to_owned());
        }
        pace.spend(entry.len()).await;
    }

    let mut custom = Vec::new();
    if let Some(custom_raw) = find_field(&top, "custom")
        && custom_raw != "null"
    {
        for entry in items(custom_raw, pace).await? {
            let parsed: CustomHost = serde_json::from_str(entry).ok()?;
            if let Ok(checked) = validate_custom(&parsed)
                && !custom.iter().any(|known: &CustomHost| known.name == checked.name)
                && custom.len() < MAX_CUSTOM
            {
                custom.push(checked);
            }
            pace.spend(entry.len()).await;
        }
    }
    Some(HostBook { enabled, custom })
}

pub async fn parse_tunnels_file(raw: &str, pace: &mut Pace) -> Option<TunnelBook> {
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Some(TunnelBook::default());
    }
    let top = fields(trimmed, pace).await?;
    let mut hosts = Vec::new();
    if let Some(hosts_raw) = find_field(&top, "hosts")
        && hosts_raw != "null"
    {
        for entry in items(hosts_raw, pace).await? {
            let value: Value = serde_json::from_str(entry).ok()?;
            let object = value.as_object()?;
            let alias = object.get("host").and_then(Value::as_str).map(str::trim);
            let enabled = object.get("enabled").and_then(Value::as_bool);
            let port = object
                .get("remotePort")
                .and_then(Value::as_u64)
                .and_then(|number| u16::try_from(number).ok());
            if let (Some(alias), Some(enabled), Some(port)) = (alias, enabled, port)
                && is_valid_alias(alias)
                && port >= MIN_REMOTE_PORT
                && !hosts.iter().any(|known: &HostTunnel| known.host == alias)
                && hosts.len() < MAX_TUNNELS
            {
                hosts.push(HostTunnel {
                    host: alias.to_owned(),
                    enabled,
                    remote_port: port,
                });
            }
            pace.spend(entry.len()).await;
        }
    }
    Some(TunnelBook { hosts })
}

pub fn extract_old_settings(
    plugins_yml: Option<&str>,
    switches_json: Option<&str>,
) -> BTreeMap<String, Value> {
    let mut settings = BTreeMap::new();
    if let Some(raw) = switches_json {
        let parsed: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).unwrap_or_default();
        collect_config_object(&parsed["plugins"]["ssh-tunnel"]["config"], &mut settings);
    }
    if let Some(raw) = plugins_yml {
        let trimmed = raw.trim_start_matches('\u{feff}').trim();
        if let Ok(Value::Array(entries)) = serde_json::from_str::<Value>(trimmed) {
            if let Some(found) = entries
                .iter()
                .find(|item| item["id"].as_str() == Some("ssh-tunnel"))
            {
                collect_config_object(&found["config"], &mut settings);
            }
        } else {
            extract_from_yaml(trimmed, &mut settings);
        }
    }
    settings
}

fn collect_config_object(config: &Value, out: &mut BTreeMap<String, Value>) {
    if let Some(choice) = config["localProxy"].as_str()
        && matches!(choice, "auto" | "clash-verge" | "v2rayn" | "custom")
    {
        out.insert("localProxy".to_owned(), Value::String(choice.to_owned()));
    }
    let port = config["customPort"]
        .as_u64()
        .or_else(|| {
            config["customPort"]
                .as_f64()
                .filter(|number| number.fract() == 0.0 && *number >= 1.0)
                .map(|number| number as u64)
        })
        .and_then(|port| u16::try_from(port).ok())
        .filter(|&port| port >= 1);
    if let Some(port) = port {
        out.insert("customPort".to_owned(), Value::from(i64::from(port)));
    }
}

fn extract_from_yaml(text: &str, out: &mut BTreeMap<String, Value>) {
    let mut in_ssh_tunnel = false;
    let mut in_config = false;
    let mut config_indent = 0usize;
    for raw_line in text.lines() {
        let content = raw_line.split('#').next().unwrap_or("");
        let trimmed = content.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indent = content.len() - content.trim_start().len();
        if let Some(after_dash) = trimmed.strip_prefix('-') {
            in_config = false;
            let entry = after_dash.trim();
            in_ssh_tunnel = yaml_id_matches(entry, "ssh-tunnel");
            if in_ssh_tunnel
                && let Some((_, inline)) = entry.split_once("config:")
                && let Ok(parsed) = serde_json::from_str::<Value>(inline.trim())
            {
                collect_config_object(&parsed, out);
            }
            continue;
        }
        if indent <= 2 && trimmed.starts_with("id:") {
            in_ssh_tunnel = yaml_id_matches(trimmed, "ssh-tunnel");
            in_config = false;
            continue;
        }
        if !in_ssh_tunnel {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("config:") {
            let rest = rest.trim();
            if rest.starts_with('{') {
                if let Ok(parsed) = serde_json::from_str::<Value>(rest) {
                    collect_config_object(&parsed, out);
                }
                in_config = false;
            } else {
                in_config = true;
                config_indent = indent;
            }
            continue;
        }
        if in_config {
            if indent <= config_indent {
                in_config = false;
                continue;
            }
            if let Some((key, raw_val)) = trimmed.split_once(':') {
                let key = key.trim();
                let val = raw_val.trim().trim_matches(|ch| ch == '"' || ch == '\'');
                if key == "localProxy" && matches!(val, "auto" | "clash-verge" | "v2rayn" | "custom") {
                    out.insert("localProxy".to_owned(), Value::String(val.to_owned()));
                } else if key == "customPort"
                    && let Ok(port) = val.parse::<u16>()
                    && port >= 1
                {
                    out.insert("customPort".to_owned(), Value::from(i64::from(port)));
                }
            }
        }
    }
}

fn yaml_id_matches(line: &str, wanted: &str) -> bool {
    let Some(rest) = line.strip_prefix("id:") else {
        return false;
    };
    let clean = rest
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches(|ch| ch == '"' || ch == '\'' || ch == '}');
    clean == wanted
}

pub async fn fetch(
    legacy: Arc<dyn Before>,
    fs: Arc<dyn Disk>,
    timer: Arc<dyn Timer>,
) -> Result<Option<ImportedOld>, OldProblem> {
    let settings_check = legacy
        .settings(Caller::default(), Wanted { keys: Vec::new() })
        .await;
    if let Ok(found) = &settings_check
        && !found.complete
    {
        return Ok(None);
    }
    let home = match legacy.home(Caller::default(), ()).await {
        Ok(home) => home.path,
        Err(_) => return Ok(None),
    };
    let Some(home) = home else {
        return Ok(Some(ImportedOld::default()));
    };
    let base = home.replace('\\', "/");
    let base = base.trim_end_matches('/');
    if base.is_empty() {
        return Ok(Some(ImportedOld::default()));
    }

    let mut pace = Pace::new(timer);
    let mut bytes_read = 0usize;

    let hosts_path = format!("{base}/{HOSTS_FILE}");
    let hosts_raw = read_text_paced(&*fs, &hosts_path, &mut pace)
        .await
        .map_err(|_| OldProblem::HostsUnreadable)?;
    let hosts = match hosts_raw {
        None => HostBook::default(),
        Some(text) => {
            bytes_read += text.len();
            parse_hosts_file(&text, &mut pace)
                .await
                .ok_or(OldProblem::HostsUnreadable)?
        }
    };

    let tunnels_path = format!("{base}/{TUNNELS_FILE}");
    let tunnels_raw = read_text_paced(&*fs, &tunnels_path, &mut pace)
        .await
        .map_err(|_| OldProblem::TunnelsUnreadable)?;
    let tunnels = match tunnels_raw {
        None => TunnelBook::default(),
        Some(text) => {
            bytes_read += text.len();
            parse_tunnels_file(&text, &mut pace)
                .await
                .ok_or(OldProblem::TunnelsUnreadable)?
        }
    };

    let yml = read_text_paced(&*fs, &format!("{base}/{PLUGINS_YML}"), &mut pace)
        .await
        .ok()
        .flatten();
    let switches = read_text_paced(&*fs, &format!("{base}/{SWITCHES_JSON}"), &mut pace)
        .await
        .ok()
        .flatten();
    if let Some(text) = &yml {
        bytes_read += text.len();
    }
    if let Some(text) = &switches {
        bytes_read += text.len();
    }
    let found_settings = extract_old_settings(yml.as_deref(), switches.as_deref());
    let mut settings = BTreeMap::new();
    if !found_settings.is_empty()
        && let Ok(written) = legacy
            .adopt_settings(Caller::default(), found_settings.clone())
            .await
    {
        for key in written {
            if let Some(value) = found_settings.get(&key) {
                settings.insert(key, value.clone());
            }
        }
    }
    if bytes_read >= TURN_BYTES {
        pace.rest().await;
    }

    Ok(Some(ImportedOld {
        hosts,
        tunnels,
        settings,
        bytes_read,
    }))
}

pub fn merge_into(hosts: &mut HostBook, tunnels: &mut TunnelBook, old: ImportedOld) {
    for custom in old.hosts.custom {
        if !hosts.custom.iter().any(|known| known.name == custom.name)
            && hosts.custom.len() < MAX_CUSTOM
        {
            hosts.custom.push(custom);
        }
    }
    for enabled in old.hosts.enabled {
        if !hosts.is_enabled(&enabled) && hosts.enabled.len() < MAX_ENABLED {
            hosts.enabled.push(enabled);
        }
    }
    for tunnel in old.tunnels.hosts {
        if tunnels.get(&tunnel.host).is_none() && tunnels.hosts.len() < MAX_TUNNELS {
            tunnels.hosts.push(tunnel);
        }
    }
}

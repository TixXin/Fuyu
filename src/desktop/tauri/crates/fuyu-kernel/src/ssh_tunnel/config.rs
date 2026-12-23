use std::{
    fs,
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};

use serde::{Deserialize, Serialize};

use fuyu_base::user_error::UserError;

use crate::agent_status::remote_hosts::is_valid_alias;

pub const FILE_NAME: &str = "ssh-tunnels.json";
const MAX_HOSTS: usize = 32;
pub const MIN_REMOTE_PORT: u16 = 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostTunnel {
    pub host: String,
    pub enabled: bool,
    pub remote_port: u16,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct TunnelsFile {
    #[serde(default)]
    hosts: Vec<HostTunnel>,
}

fn is_valid(tunnel: &HostTunnel) -> bool {
    is_valid_alias(&tunnel.host) && tunnel.remote_port >= MIN_REMOTE_PORT
}

pub fn read(app_dir: &Path) -> Vec<HostTunnel> {
    load(app_dir).unwrap_or_default()
}

fn load(app_dir: &Path) -> Result<Vec<HostTunnel>, UserError> {
    let unreadable = || UserError::new("sshTunnel.unreadable", "Could not read the saved SSH tunnels; they are kept as they are.");
    let text = fuyu_base::fs_write::read_if_there(&app_dir.join(FILE_NAME)).map_err(|error| unreadable().detail(error))?.unwrap_or_default();
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let file = serde_json::from_str::<TunnelsFile>(text).map_err(|error| unreadable().detail(error))?;
    let mut hosts: Vec<HostTunnel> = Vec::new();
    for tunnel in file.hosts.into_iter().filter(is_valid) {
        if !hosts.iter().any(|known| known.host == tunnel.host) {
            hosts.push(tunnel);
        }
    }
    hosts.truncate(MAX_HOSTS);
    Ok(hosts)
}

fn lock() -> MutexGuard<'static, ()> {
    static CHANGING: Mutex<()> = Mutex::new(());
    CHANGING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn set(app_dir: &Path, host: &str, enabled: bool, remote_port: Option<u16>) -> Result<Vec<HostTunnel>, UserError> {
    let host = host.trim();
    if !is_valid_alias(host) {
        return Err(UserError::new("remoteHosts.host", format!("\"{host}\" is not an SSH host name.")).arg("host", host));
    }
    let _changing = lock();
    let mut hosts = load(app_dir)?;
    let index = hosts.iter().position(|known| known.host == host);
    match (remote_port, index) {
        (None, _) if enabled => {
            return Err(UserError::new("sshTunnel.needPort", format!("Set the port on {host} first.")).arg("host", host));
        }
        (None, Some(index)) => {
            hosts.remove(index);
        }
        (None, None) => {}
        (Some(port), _) if port < MIN_REMOTE_PORT => {
            return Err(UserError::new("sshTunnel.remotePort", format!("The port on the server must be {MIN_REMOTE_PORT}–65535.")).arg("min", MIN_REMOTE_PORT));
        }
        (Some(remote_port), Some(index)) => hosts[index] = HostTunnel { host: host.to_string(), enabled, remote_port },
        (Some(_), None) if hosts.len() >= MAX_HOSTS => {
            return Err(UserError::new("sshTunnel.tooMany", format!("At most {MAX_HOSTS} hosts.")).arg("max", MAX_HOSTS));
        }
        (Some(remote_port), None) => hosts.push(HostTunnel { host: host.to_string(), enabled, remote_port }),
    }
    let text = serde_json::to_string_pretty(&TunnelsFile { hosts: hosts.clone() })
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?;
    fs::create_dir_all(app_dir).map_err(|error| {
        UserError::new("file.create", format!("Could not create {}.", app_dir.display()))
            .arg("path", app_dir.display().to_string())
            .detail(error)
    })?;
    fuyu_base::fs_write::replace_file_durably(&app_dir.join(FILE_NAME), text.as_bytes())
        .map_err(|error| UserError::new("sshTunnel.save", "Could not save the SSH tunnels.").detail(error))?;
    Ok(hosts)
}

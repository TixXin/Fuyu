use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

use fuyu_base::user_error::UserError;

use super::identity::is_fingerprint;
use crate::sync::stored_file::{self, LoadError};

pub const FILE_NAME: &str = "sync-lan-peers.json";
const VERSION: u32 = 1;
const MAX_NAME: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Peer {
    pub fingerprint: String,
    pub device_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(default)]
    pub paired_at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    pub peers: Vec<Peer>,
    #[serde(default)]
    pub clip_push: bool,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
}

pub fn clean_name(name: &str) -> String {
    name.chars().filter(|ch| !ch.is_control()).take(MAX_NAME).collect::<String>().trim().to_string()
}

fn usable(peer: &Peer) -> bool {
    is_fingerprint(&peer.fingerprint) && crate::sync::device::is_valid_id(&peer.device_id)
}

pub fn load_failed(error: LoadError) -> UserError {
    match error {
        LoadError::Unreadable(why) => UserError::new("sync.lanPeersUnreadable", "The list of paired devices can't be read right now, so nothing is synced; Fuyu tries again in a few minutes.").detail(why),
        LoadError::Damaged(why) => UserError::new("sync.lanPeersDamaged", "The list of paired devices is damaged. Pair the devices again.").detail(why),
    }
}

pub fn load(dir: &Path) -> Result<Saved, LoadError> {
    let Some(file) = stored_file::load::<Saved>(&dir.join(FILE_NAME))? else {
        return Ok(Saved::default());
    };
    let mut peers: Vec<Peer> = Vec::new();
    for mut peer in file.peers.into_iter().filter(usable) {
        peer.name = clean_name(&peer.name);
        if !peers.iter().any(|kept| kept.fingerprint == peer.fingerprint) {
            peers.push(peer);
        }
    }
    Ok(Saved { version: VERSION, peers, clip_push: file.clip_push })
}

pub fn save(dir: &Path, saved: &Saved) -> Result<(), String> {
    let file = Saved { version: VERSION, ..saved.clone() };
    let text = serde_json::to_string_pretty(&file).map_err(|error| format!("Could not encode the paired devices: {error}"))?;
    fs::create_dir_all(dir).map_err(|error| format!("Could not create {}: {error}", dir.display()))?;
    let path = dir.join(FILE_NAME);
    fuyu_base::fs_write::replace_file_durably(&path, text.as_bytes()).map_err(|error| format!("Could not write {}: {error}", path.display()))
}

pub fn upsert(peers: &mut Vec<Peer>, peer: Peer) {
    peers.retain(|kept| kept.fingerprint != peer.fingerprint && kept.device_id != peer.device_id);
    peers.push(peer);
}

pub fn remember_address(peers: &mut [Peer], fingerprint: &str, address: &str) -> bool {
    match peers.iter_mut().find(|peer| peer.fingerprint == fingerprint) {
        Some(peer) if peer.address.as_deref() != Some(address) => {
            peer.address = Some(address.to_string());
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(fp: char, device: &str) -> Peer {
        Peer { fingerprint: fp.to_string().repeat(64), device_id: device.into(), name: "Mac\u{7}  ".into(), address: None, paired_at: 1 }
    }

    #[test]
    fn peers_round_trip_and_drop_broken_or_duplicate_rows() {
        let dir = std::env::temp_dir().join(format!("fuyu-lan-peers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert!(load(&dir).unwrap().peers.is_empty());
        let mut peers = vec![peer('a', "d1")];
        upsert(&mut peers, peer('b', "d2"));
        upsert(&mut peers, peer('c', "d1"));
        assert_eq!(peers.iter().map(|p| p.device_id.as_str()).collect::<Vec<_>>(), ["d2", "d1"]);
        assert!(remember_address(&mut peers, &"b".repeat(64), "192.168.1.5:47321"));
        assert!(!remember_address(&mut peers, &"b".repeat(64), "192.168.1.5:47321"));
        let mut broken = peers.clone();
        broken.push(Peer { fingerprint: "zz".into(), ..peer('d', "d3") });
        broken.push(peer('b', "d4"));
        save(&dir, &Saved { peers: broken, clip_push: true, ..Saved::default() }).unwrap();
        let saved = load(&dir).unwrap();
        assert!(saved.clip_push);
        let back = saved.peers;
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].name, "Mac");
        assert_eq!(back[0].address.as_deref(), Some("192.168.1.5:47321"));
        fs::write(dir.join(FILE_NAME), "{oops").unwrap();
        assert!(matches!(load(&dir), Err(LoadError::Damaged(_))));
        let _ = fs::remove_dir_all(&dir);
    }
}

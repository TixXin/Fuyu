use std::sync::Arc;

use fuyu_plugin::api::{Caller, Failure};
use fuyu_system_base::Bytes;
use fuyu_system_base::timer::Wait;
use fuyu_system_machine::crypto::{Keep, Load, Sign};
use serde::{Deserialize, Serialize};

use crate::services::{Crypto, Timer};
use crate::wire::{b64, is_id, sha256_bytes};

pub const RETIRING_MS: u64 = 30 * 24 * 60 * 60 * 1000;
pub const MAX_RETIRING: usize = 16;

const PROVED: &str = "r2-";
const SAVE_WAITS_MS: [u64; 3] = [0, 300, 1500];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Room {
    pub id: String,
    pub proved: bool,
}

impl Room {
    pub fn secret(&self) -> Option<String> {
        self.proved.then(|| secret_name(&self.id))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Retiring {
    pub room: Room,
    pub until: u64,
    pub waiting: Vec<String>,
    pub after: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rooms {
    pub active: Option<Room>,
    pub retiring: Vec<Retiring>,
}

pub fn secret_name(room: &str) -> String {
    format!("room.{room}")
}

pub fn room_of(public: &[u8]) -> String {
    let digest = b64(&sha256_bytes(&[b"fuyu-room/v2|", public]));
    format!("{PROVED}{}", &digest[..32])
}

pub fn is_proved(room: &str) -> bool {
    room.starts_with(PROVED)
}

impl Rooms {
    pub fn turn(&mut self, next: Room, left: &[String], now_ms: u64, last_session: u64) {
        let Some(previous) = self.active.replace(next.clone()) else {
            return;
        };
        if left.is_empty() {
            self.retiring.clear();
            return;
        }
        let mut carried = std::mem::take(&mut self.retiring);
        carried.retain_mut(|one| {
            one.waiting.retain(|device| left.contains(device));
            one.until > now_ms && one.room.id != previous.id && one.room.id != next.id && !one.waiting.is_empty()
        });
        let still_older = |device: &&String| carried.iter().any(|one| one.waiting.contains(device));
        let waiting: Vec<String> = left.iter().filter(|device| !still_older(device)).cloned().collect();
        if !waiting.is_empty() {
            self.retiring.push(Retiring { room: previous, until: now_ms + RETIRING_MS, waiting, after: last_session });
        }
        self.retiring.append(&mut carried);
        self.retiring.truncate(MAX_RETIRING);
    }

    pub fn settle(&mut self, verified: &[(String, u64)], now_ms: u64) -> bool {
        let before = self.retiring.clone();
        self.retiring.retain_mut(|one| {
            let after = one.after;
            one.waiting.retain(|device| !verified.iter().any(|(known, no)| known == device && *no > after));
            one.until > now_ms && !one.waiting.is_empty()
        });
        self.retiring != before
    }

    pub fn secrets(&self) -> Vec<String> {
        self.active.iter().chain(self.retiring.iter().map(|one| &one.room)).filter_map(Room::secret).collect()
    }
}

pub async fn new_room(crypto: Arc<dyn Crypto>, timer: Arc<dyn Timer>) -> Result<Room, Failure> {
    let pair = crypto.make(Caller::default(), ()).await?;
    let room = Room { id: room_of(&pair.public.0), proved: true };
    let mut kept = keep(&*crypto, pair.key, &room).await;
    for millis in SAVE_WAITS_MS {
        if kept.is_ok() {
            break;
        }
        let _ = timer.wait(Caller::default(), Wait::new(millis)).await;
        kept = keep(&*crypto, pair.key, &room).await;
    }
    let _ = crypto.forget(Caller::default(), vec![pair.key]).await;
    kept.map(|()| room)
}

async fn keep(crypto: &dyn Crypto, key: u64, room: &Room) -> Result<(), Failure> {
    crypto.keep(Caller::default(), Keep::new().with_key(key).with_name(secret_name(&room.id))).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Join<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    room_id: &'a str,
    device_id: &'a str,
    role: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    access_code: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    room_proof: Option<Proof>,
}

#[derive(Serialize)]
struct Proof {
    v: u32,
    pk: String,
    ts: u64,
    nonce: String,
    sig: String,
}

pub struct Entering {
    pub room: String,
    pub key: Option<RoomKey>,
    pub desktop: String,
    pub access_code: Option<String>,
    pub now_ms: u64,
}

pub enum RoomKey {
    Kept(String),
    Held { key: u64, public: Vec<u8> },
}

pub async fn join(crypto: Arc<dyn Crypto>, entering: Entering) -> Result<String, Failure> {
    let Entering { room, key, desktop, access_code, now_ms } = entering;
    let room_proof = match key {
        None => None,
        Some(RoomKey::Held { key, public }) => Some(prove(&*crypto, key, &public, &room, &desktop, now_ms).await?),
        Some(RoomKey::Kept(name)) => {
            let load = Load::new().with_name(name).with_create(false);
            let pair = crypto.load(Caller::default(), load).await?.ok_or_else(|| Failure::new("gone", "the key of the room is gone"))?;
            let proof = prove(&*crypto, pair.key, &pair.public.0, &room, &desktop, now_ms).await;
            let _ = crypto.forget(Caller::default(), vec![pair.key]).await;
            Some(proof?)
        }
    };
    let join = Join {
        kind: "join",
        room_id: &room,
        device_id: &desktop,
        role: "desktop",
        access_code: access_code.as_deref().filter(|code| !code.is_empty()),
        room_proof,
    };
    Ok(serde_json::to_string(&join).unwrap_or_default())
}

pub fn proof_text(room: &str, desktop: &str, now_ms: u64, nonce: &str) -> String {
    format!("fuyu-room-proof/v2|{room}|{desktop}|{now_ms}|{nonce}")
}

async fn prove(crypto: &dyn Crypto, key: u64, public: &[u8], room: &str, desktop: &str, now_ms: u64) -> Result<Proof, Failure> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|error| Failure::new("failed", error.to_string()))?;
    let nonce = b64(&bytes);
    let said = proof_text(room, desktop, now_ms, &nonce);
    let signed = crypto.sign(Caller::default(), Sign::new().with_key(key).with_data(Bytes(said.into_bytes()))).await?;
    Ok(Proof { v: 2, pk: b64(public), ts: now_ms, nonce, sig: b64(&signed.0) })
}

#[derive(Debug, Default)]
pub struct OldRooms {
    pub rooms: Rooms,
    pub secrets: Vec<(String, String)>,
}

pub fn read_old(kept: Option<&str>, book_room: &str, devices: &[String], now_ms: u64) -> OldRooms {
    let mut found = OldRooms::default();
    let kept: serde_json::Value = kept.and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default();
    let mut read = |value: &serde_json::Value| -> Option<Room> {
        let id = value.get("room")?.as_str().filter(|id| is_id(id))?.to_owned();
        let Some(secret) = value.get("secret") else {
            return Some(Room { id, proved: false });
        };
        let secret = secret.as_str()?;
        let bytes = crate::wire::unb64(secret).filter(|bytes| bytes.len() == 96)?;
        let mut public = vec![4];
        public.extend_from_slice(&bytes[32..]);
        if room_of(&public) != id {
            return None;
        }
        found.secrets.push((secret_name(&id), secret.to_owned()));
        Some(Room { id, proved: true })
    };
    let active = kept.get("active").and_then(&mut read).filter(|room| room.proved);
    for one in kept.get("retiring").and_then(serde_json::Value::as_array).into_iter().flatten().take(MAX_RETIRING) {
        let until = one.get("expiresAt").and_then(serde_json::Value::as_f64).unwrap_or_default() as u64;
        let waiting: Vec<String> = one
            .get("pendingDeviceIds")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|id| id.as_str().map(str::to_owned))
            .filter(|id| devices.contains(id))
            .collect();
        if until <= now_ms || waiting.is_empty() {
            continue;
        }
        if let Some(room) = read(one) {
            found.rooms.retiring.push(Retiring { room, until, waiting, after: 0 });
        }
    }
    if active.is_none() && !devices.is_empty() && is_id(book_room) && !is_proved(book_room) {
        let room = Room { id: book_room.to_owned(), proved: false };
        found.rooms.retiring.insert(0, Retiring { room, until: now_ms + RETIRING_MS, waiting: devices.to_vec(), after: 0 });
    }
    found.rooms.active = active;
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(id: &str) -> Room {
        Room { id: id.into(), proved: true }
    }

    fn ids(devices: &[&str]) -> Vec<String> {
        devices.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn a_phone_still_waits_in_the_only_room_it_knows() {
        let mut rooms = Rooms { active: Some(room("a")), ..Rooms::default() };
        rooms.turn(room("b"), &ids(&["p1", "p2"]), 0, 5);
        assert!(rooms.settle(&[("p1".into(), 6), ("p2".into(), 5)], 1));
        rooms.turn(room("c"), &ids(&["p1", "p2"]), 2, 8);
        assert_eq!(rooms.active, Some(room("c")));
        assert_eq!(rooms.retiring[0].room, room("b"));
        assert_eq!(rooms.retiring[0].waiting, ids(&["p1"]));
        assert_eq!(rooms.retiring[1].room, room("a"));
        assert_eq!(rooms.retiring[1].waiting, ids(&["p2"]));
        assert!(rooms.settle(&[("p1".into(), 9), ("p2".into(), 9)], 3));
        assert!(rooms.retiring.is_empty());
        assert_eq!(rooms.secrets(), ["room.c"]);
    }

    #[test]
    fn an_old_room_goes_after_thirty_days_or_with_the_last_phone() {
        let mut rooms = Rooms { active: Some(room("a")), ..Rooms::default() };
        rooms.turn(room("b"), &ids(&["p1"]), 0, 0);
        assert!(!rooms.settle(&[], RETIRING_MS - 1));
        assert!(rooms.settle(&[], RETIRING_MS));
        rooms.turn(room("c"), &ids(&["p1"]), 0, 0);
        rooms.turn(room("d"), &[], 0, 0);
        assert!(rooms.retiring.is_empty());
    }

    #[test]
    fn a_removed_phone_holds_no_room_open() {
        let mut rooms = Rooms { active: Some(room("a")), ..Rooms::default() };
        rooms.turn(room("b"), &ids(&["p1", "p2"]), 0, 0);
        rooms.turn(room("c"), &ids(&["p2"]), 0, 0);
        assert_eq!(rooms.retiring.len(), 1);
        assert_eq!(rooms.retiring[0].room, room("a"));
        assert_eq!(rooms.retiring[0].waiting, ids(&["p2"]));
    }

    #[test]
    fn the_room_of_an_older_version_stays_open_for_its_phones() {
        let old = read_old(None, "room-abcdefgh", &ids(&["p1"]), 7);
        assert_eq!(old.rooms.active, None);
        assert_eq!(old.rooms.retiring[0].room, Room { id: "room-abcdefgh".into(), proved: false });
        assert_eq!(old.rooms.retiring[0].until, 7 + RETIRING_MS);
        assert!(read_old(None, "room-abcdefgh", &[], 7).rooms.retiring.is_empty());
        let wrong = format!(r#"{{"active":{{"room":"r2-wrongwrong","secret":"{}"}}}}"#, b64(&[1; 96]));
        assert_eq!(read_old(Some(&wrong), "", &ids(&["p1"]), 7).rooms, Rooms::default());
    }
}

use serde::{Deserialize, Serialize};

use crate::hello::Hello;
use crate::wire::{b64, cut, is_id, same_text};

pub const MAX_DEVICES: usize = 16;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub public_key: String,
    pub paired_at: u64,
    pub last_seen_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paired_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub renamed_at: Option<u64>,
}

impl Device {
    pub fn is(&self, public: &str) -> bool {
        same_text(&self.public_key, public)
    }

    pub fn former(&self) -> Option<&str> {
        let differs = |name: &&str| *name != self.name;
        self.paired_name.as_deref().filter(differs).or_else(|| self.previous_name.as_deref().filter(differs))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Book {
    pub desktop_id: String,
    pub devices: Vec<Device>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Damaged;

impl Book {
    pub fn start(&mut self) {
        if self.desktop_id.is_empty() {
            let mut bytes = [0; 12];
            if getrandom::fill(&mut bytes).is_ok() {
                self.desktop_id = format!("desk-{}", b64(&bytes));
            }
        }
    }

    pub fn find(&self, id: &str) -> Option<&Device> {
        self.devices.iter().find(|device| device.id == id)
    }

    pub fn knows(&self, id: &str, public: &str) -> bool {
        self.find(id).is_some_and(|device| device.is(public))
    }

    pub fn is_full(&self) -> bool {
        self.devices.len() >= MAX_DEVICES
    }

    pub fn add(&mut self, hello: &Hello, now_ms: u64) {
        let name = hello.label();
        let before = self.devices.iter().position(|device| device.id == hello.device);
        let mut device = Device {
            id: hello.device.clone(),
            name: name.clone(),
            public_key: hello.public.clone(),
            paired_at: now_ms,
            last_seen_at: now_ms,
            ..Device::default()
        };
        let Some(at) = before else {
            self.devices.push(device);
            return;
        };
        let old = &self.devices[at];
        let paired = old.paired_name.clone().unwrap_or_else(|| old.name.clone());
        if !paired.is_empty() && paired != name {
            device.previous_name = if old.name == name { old.previous_name.clone() } else { Some(old.name.clone()) };
            device.paired_name = Some(paired);
            device.renamed_at = Some(now_ms);
        }
        self.devices[at] = device;
    }

    pub fn rename(&mut self, id: &str, name: &str, now_ms: u64) {
        let Some(device) = self.devices.iter_mut().find(|device| device.id == id) else { return };
        if name.is_empty() || device.name == name {
            return;
        }
        let old = std::mem::replace(&mut device.name, name.to_owned());
        device.paired_name.get_or_insert_with(|| old.clone());
        device.previous_name = Some(old);
        device.renamed_at = Some(now_ms);
    }

    pub fn seen(&mut self, id: &str, now_ms: u64) {
        if let Some(device) = self.devices.iter_mut().find(|device| device.id == id) {
            device.last_seen_at = now_ms;
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.devices.len();
        self.devices.retain(|device| device.id != id);
        self.devices.len() != before
    }

    pub fn read_old(text: &str) -> Result<(Book, String), Damaged> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Old {
            desktop_id: String,
            #[serde(default)]
            room: serde_json::Value,
            devices: Vec<serde_json::Value>,
        }
        let old: Old = serde_json::from_str(text).map_err(|_| Damaged)?;
        if !is_id(&old.desktop_id) {
            return Err(Damaged);
        }
        let devices = old.devices.into_iter().filter_map(read_device).take(MAX_DEVICES).collect();
        let room = old.room.as_str().filter(|room| is_id(room)).unwrap_or_default().to_owned();
        Ok((Book { desktop_id: old.desktop_id, devices }, room))
    }
}

fn read_device(value: serde_json::Value) -> Option<Device> {
    let text = |key: &str| value.get(key).and_then(serde_json::Value::as_str);
    let time = |key: &str| value.get(key).and_then(serde_json::Value::as_f64).filter(|at| *at >= 0.0).map(|at| at as u64);
    let label = |key: &str| text(key).map(|name| cut(name.trim(), 64)).filter(|name| !name.is_empty());
    Some(Device {
        id: text("id")?.to_owned(),
        name: text("name")?.to_owned(),
        public_key: text("publicKey")?.to_owned(),
        paired_at: time("pairedAt")?,
        last_seen_at: time("lastSeenAt")?,
        paired_name: label("pairedName"),
        previous_name: label("previousName"),
        renamed_at: time("renamedAt"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello(name: &str) -> Hello {
        Hello { device: "phone-0001".into(), public: "key".into(), name: name.into(), ..Hello::default() }
    }

    #[test]
    fn a_phone_paired_again_keeps_its_place_and_its_old_names() {
        let mut book = Book::default();
        book.add(&hello("First"), 1);
        book.add(&hello("Second"), 2);
        let device = &book.devices[0];
        assert_eq!((book.devices.len(), device.paired_at), (1, 2));
        assert_eq!(device.former(), Some("First"));
        book.rename("phone-0001", "Third", 3);
        let device = book.find("phone-0001").unwrap();
        assert_eq!(device.previous_name.as_deref(), Some("Second"));
        assert_eq!((device.former(), device.renamed_at), (Some("First"), Some(3)));
    }

    #[test]
    fn a_phone_without_a_name_goes_by_its_id() {
        let mut book = Book::default();
        book.add(&hello(""), 1);
        assert_eq!(book.devices[0].name, "phone-00");
    }

    #[test]
    fn the_old_list_is_read_and_a_damaged_one_is_not_taken_for_empty() {
        let old = r#"{"desktopId":"desk-abcdefgh","room":"room-abcdefgh","devices":[
            {"id":"phone-0001","name":"Phone","publicKey":"k","pairedAt":5,"lastSeenAt":6,"pairedName":" Old ","push":{"token":"t"}},
            {"id":"phone-0002"}]}"#;
        let (book, room) = Book::read_old(old).unwrap();
        assert_eq!((book.desktop_id.as_str(), room.as_str()), ("desk-abcdefgh", "room-abcdefgh"));
        assert_eq!(book.devices.len(), 1);
        assert_eq!(book.devices[0].paired_name.as_deref(), Some("Old"));
        assert_eq!(Book::read_old("{"), Err(Damaged));
        assert_eq!(Book::read_old(r#"{"desktopId":"x","devices":[]}"#), Err(Damaged));
        assert_eq!(Book::read_old(r#"{"desktopId":"desk-abcdefgh"}"#), Err(Damaged));
    }
}

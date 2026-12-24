use std::collections::{HashMap, HashSet};

use fuyu_system_integration::notify::Sender;

use super::others::Key;

const MAX_RECENT: usize = 100;
pub(super) const LOOKS_BETWEEN_READS: u32 = 10;

struct Recent {
    sender: Sender,
    at_ms: i64,
}

struct Texts {
    read: Vec<String>,
    looks: u32,
}

struct Kept {
    sender: Option<Sender>,
    texts: Option<Texts>,
}

#[derive(Default)]
pub(super) struct Known {
    shown: HashMap<Key, Kept>,
    recent: Vec<Recent>,
}

impl Known {
    pub fn sender(&mut self, key: Key, read: impl FnOnce() -> Option<Sender>) -> Option<Sender> {
        if let Some(known) = self.shown.get(&key) {
            return known.sender.clone();
        }
        let sender = read().filter(|sender| !sender.id.trim().is_empty());
        if let Some(sender) = &sender {
            self.remember(sender.clone(), key.at_ms);
        }
        let kept = Kept {
            sender: sender.clone(),
            texts: None,
        };
        self.shown.insert(key, kept);
        sender
    }

    pub fn texts(&mut self, key: Key, read: impl FnOnce() -> Vec<String>) -> Vec<String> {
        let Some(kept) = self.shown.get_mut(&key) else {
            return read();
        };
        if let Some(texts) = &mut kept.texts
            && texts.looks < LOOKS_BETWEEN_READS
        {
            texts.looks += 1;
            return texts.read.clone();
        }
        let read = read();
        kept.texts = (!read.is_empty()).then(|| Texts {
            read: read.clone(),
            looks: 1,
        });
        read
    }

    pub fn keep(&mut self, there: &HashSet<Key>) {
        self.shown.retain(|key, _| there.contains(key));
    }

    pub fn forget_shown(&mut self) {
        self.shown = HashMap::new();
    }

    pub fn recent(&self) -> Vec<Sender> {
        let recent = self.recent.iter();
        recent.map(|recent| recent.sender.clone()).collect()
    }

    #[cfg(test)]
    pub fn shown(&self) -> usize {
        self.shown.len()
    }

    fn remember(&mut self, mut sender: Sender, mut at_ms: i64) {
        let id = sender.id.to_lowercase();
        let before = self
            .recent
            .iter()
            .position(|recent| recent.sender.id.to_lowercase() == id);
        if let Some(before) = before.map(|index| self.recent.remove(index)) {
            at_ms = at_ms.max(before.at_ms);
            if sender.name.trim().is_empty() {
                sender.name = before.sender.name;
            }
        }
        let place = self.recent.partition_point(|recent| recent.at_ms > at_ms);
        self.recent.insert(place, Recent { sender, at_ms });
        self.recent.truncate(MAX_RECENT);
    }
}

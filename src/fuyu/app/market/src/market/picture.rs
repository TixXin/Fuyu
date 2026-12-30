use std::{collections::VecDeque, sync::{Arc, Mutex, PoisonError}};

use serde::Deserialize;
use serde_json::Value;

use super::{Market, Stuck, index::{Hosts, is_address, is_hex}};

pub(super) const LARGEST: usize = 2 << 20;
const KEPT_MOST: usize = 8 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Shot {
    pub url: String,
    pub sha256: String,
}

impl Shot {
    pub(super) fn first(release: &Value, hosts: Hosts) -> Option<Self> {
        let listed = release.get("screenshots")?.as_array()?;
        listed.iter().filter_map(|one| Self::deserialize(one).ok()).find(|shot| is_address(&shot.url, hosts) && is_hex(&shot.sha256, 64))
    }
}

#[derive(Default)]
pub(super) struct Pictures(Mutex<VecDeque<(String, Arc<[u8]>)>>);

impl Pictures {
    fn get(&self, sha256: &str) -> Option<Arc<[u8]>> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.iter().find(|(known, _)| known == sha256).map(|(_, bytes)| Arc::clone(bytes))
    }

    fn keep(&self, sha256: &str, bytes: &Arc<[u8]>) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|(known, _)| known != sha256);
        kept.push_back((sha256.to_owned(), Arc::clone(bytes)));
        while kept.iter().map(|(_, bytes)| bytes.len()).sum::<usize>() > KEPT_MOST {
            kept.pop_front();
        }
    }
}

impl Market {
    pub async fn picture(&self, shot: &Shot) -> Result<Arc<[u8]>, Stuck> {
        if let Some(bytes) = self.pictures.get(&shot.sha256) {
            return Ok(bytes);
        }
        let bytes: Arc<[u8]> = self.fetcher.picture(&shot.url, &shot.sha256).await?.into();
        self.pictures.keep(&shot.sha256, &bytes);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_listed_picture_must_be_safe_to_fetch_and_a_bad_one_is_passed_over() {
        let good = json!({"url": "https://example.invalid/a.png", "sha256": "a".repeat(64)});
        let first = |shots: Value| Shot::first(&json!({ "screenshots": shots }), Hosts::Any);
        assert_eq!(first(json!([good])).unwrap().url, "https://example.invalid/a.png");
        let plain = json!({"url": "http://example.invalid/a.png", "sha256": "a".repeat(64)});
        let unsure = json!({"url": "https://example.invalid/b.png", "sha256": "short"});
        assert_eq!(first(json!([plain, unsure, 7, good])).unwrap().url, "https://example.invalid/a.png");
        assert_eq!(first(json!([plain, unsure])), None);
        assert_eq!(first(json!("https://example.invalid/a.png")), None);
        assert_eq!(Shot::first(&json!({}), Hosts::Any), None);
    }

    #[test]
    fn the_oldest_pictures_leave_when_there_are_too_many() {
        let pictures = Pictures::default();
        let one: Arc<[u8]> = vec![0; LARGEST].into();
        for name in ["a", "b", "c", "d", "e"] {
            pictures.keep(name, &one);
        }
        assert!(pictures.get("a").is_none());
        assert!(["b", "c", "d", "e"].iter().all(|name| pictures.get(name).is_some()));
    }
}

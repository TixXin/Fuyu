use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{
    index::{Listing, Release},
    sign::{Key, Signature, signer},
};

const OLD_COMMIT: &str = "fuyu-plugin-commit/1";
const COMMIT: &str = "fuyu-plugin-commit/2";
const ENDORSED: &str = "fuyu-plugin-key/1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthorKey {
    #[serde(flatten)]
    pub key: Key,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endorsed_by: Option<Signature>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pin {
    pub repository: String,
    #[serde(default)]
    pub keys: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    Repository,
    Signer,
}

pub fn commit_text(id: &str, release: &Release) -> String {
    let domain = if release.legacy_signature { OLD_COMMIT } else { COMMIT };
    let mut text = [domain, id, release.version_text(), &release.repository, &release.commit].join("\n");
    if !release.legacy_signature {
        text.push('\n');
        text.push_str(release.runtime.as_str());
    }
    text
}

pub fn endorsement_text(id: &str, key: &Key) -> String {
    [ENDORSED, id, &key.key_id, &key.public_key].join("\n")
}

pub fn author<'l>(listing: &'l Listing, release: &Release) -> Option<&'l AuthorKey> {
    let signature = release.author_signature.as_ref()?;
    let author = listing.author_keys.iter().find(|author| author.key.key_id == signature.key_id)?;
    let text = commit_text(&listing.id, release);
    let keys = std::slice::from_ref(&author.key);
    signer(text.as_bytes(), std::slice::from_ref(signature), keys).map(|_| author)
}

fn endorser<'l>(listing: &'l Listing, author: &AuthorKey) -> Option<&'l AuthorKey> {
    let signature = author.endorsed_by.as_ref()?;
    let by = listing.author_keys.iter().find(|other| other.key.key_id == signature.key_id)?;
    let text = endorsement_text(&listing.id, &author.key);
    let keys = std::slice::from_ref(&by.key);
    signer(text.as_bytes(), std::slice::from_ref(signature), keys).map(|_| by)
}

fn is_pinned(listing: &Listing, author: &AuthorKey, pin: &Pin) -> bool {
    let mut seen = BTreeSet::new();
    let mut now = Some(author);
    while let Some(author) = now {
        if pin.keys.contains(&author.key.key_id) {
            return true;
        }
        if !seen.insert(&author.key.key_id) {
            return false;
        }
        now = endorser(listing, author);
    }
    false
}

pub fn moved(listing: &Listing, release: &Release, pin: Option<&Pin>) -> Option<Moved> {
    let pin = pin?;
    if pin.repository != release.repository {
        return Some(Moved::Repository);
    }
    if listing.official {
        return None;
    }
    let known = author(listing, release).is_some_and(|author| is_pinned(listing, author, pin));
    (!known).then_some(Moved::Signer)
}

pub fn pin(listing: &Listing, release: &Release, before: Option<&Pin>) -> Pin {
    let mut keys = before
        .filter(|_| moved(listing, release, before).is_none())
        .map(|pin| pin.keys.clone())
        .unwrap_or_default();
    keys.extend(author(listing, release).map(|author| author.key.key_id.clone()));
    Pin {
        repository: release.repository.clone(),
        keys,
    }
}

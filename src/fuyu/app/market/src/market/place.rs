use serde::Deserialize;

use super::{
    index::{Hosts, is_address},
    sign::{Key, Trust},
};

const FOLDER: &str = "https://raw.githubusercontent.com/TixXin/fuyu-plugins/main";
pub(crate) const MIRRORS: [&str; 4] = [
    "https://gh-proxy.org/",
    "https://gh-proxy.com/",
    "https://hk.gh-proxy.org/",
    "https://ghproxy.net/",
];
const INDEX_KEY: (&str, &str) = ("d5a27e09caa2594b", "eDA1G3SVRyRrRYn6MrI7D3MPSANyngEApnk0U1v9tfE=");
const REVOCATION_KEY: (&str, &str) = ("63fd60abfbf525be", "GlFZU5NMzeKCWMUrp9euiH/Eemc0H6W2wDqolVd99ig=");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub folder: String,
    pub mirrors: Vec<String>,
    pub trust: Trust,
    pub hosts: Hosts,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ForTrying {
    folder: String,
    #[serde(default)]
    mirrors: Vec<String>,
    index: Key,
    revocation: Key,
}

impl Default for Place {
    fn default() -> Self {
        let key = |(id, key): (&str, &str)| vec![Key { key_id: id.into(), public_key: key.into() }];
        Self {
            folder: FOLDER.into(),
            mirrors: MIRRORS.map(String::from).into(),
            trust: Trust { index: key(INDEX_KEY), revocation: key(REVOCATION_KEY) },
            hosts: Hosts::Any,
        }
    }
}

impl Place {
    pub fn for_trying(file: &[u8]) -> Result<Self, String> {
        let read: ForTrying = serde_json::from_slice(file).map_err(|error| error.to_string())?;
        let place = Self {
            folder: read.folder.trim_end_matches('/').to_owned(),
            mirrors: read.mirrors,
            trust: Trust { index: vec![read.index], revocation: vec![read.revocation] },
            hosts: Hosts::AlsoThisMachine,
        };
        let sound = [&place.folder].into_iter().chain(&place.mirrors).all(|url| is_address(url, place.hosts)) && place.trust.is_sound();
        sound.then_some(place).ok_or_else(|| "its address or its keys cannot be used".into())
    }

    pub fn of(&self, name: &str) -> String {
        format!("{}/{name}", self.folder)
    }
}

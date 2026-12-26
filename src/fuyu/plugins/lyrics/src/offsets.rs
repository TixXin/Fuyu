use std::collections::BTreeMap;

use fuyu_contracts_media::media::{Clock, Player, Song};
use serde::{Deserialize, Serialize};

pub const BROWSER_MS: i64 = -380;
pub const NATIVE_MS: i64 = -280;
pub const STEP_MS: i64 = 500;
pub const LIMIT_MS: i64 = 10_000;
pub const MAX_PLAYERS: usize = 64;
pub const MAX_SONGS: usize = 500;

const GRAIN_MS: i64 = 100;
const GLOBAL_LIMIT_MS: f64 = 3_000.0;

const BROWSERS: [&str; 26] = [
    "chrome",
    "chromium",
    "msedge",
    "edge",
    "edgemac",
    "firefox",
    "safari",
    "brave",
    "opera",
    "vivaldi",
    "arc",
    "zen",
    "floorp",
    "waterfox",
    "librewolf",
    "thorium",
    "yandex",
    "qqbrowser",
    "360chrome",
    "360chromex",
    "360se",
    "sogouexplorer",
    "quark",
    "browser",
    "thebrowser",
    "microsoftedge",
];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Kept(Vec<(String, i64)>);

pub fn rounded(ms: i64) -> i64 {
    let ms = ms.clamp(-LIMIT_MS, LIMIT_MS);
    (ms as f64 / GRAIN_MS as f64).round() as i64 * GRAIN_MS
}

impl Kept {
    pub fn get(&self, key: &str) -> i64 {
        self.0.iter().find(|(known, _)| known == key).map_or(0, |(_, ms)| *ms)
    }

    pub fn set(&mut self, key: &str, ms: i64, most: usize) {
        if key.is_empty() {
            return;
        }
        self.0.retain(|(known, _)| known != key);
        let ms = rounded(ms);
        if ms != 0 {
            self.0.push((key.to_owned(), ms));
        }
        let spare = self.0.len().saturating_sub(most);
        self.0.drain(..spare);
    }

    pub fn all(&self) -> BTreeMap<&str, i64> {
        self.0.iter().map(|(key, ms)| (key.as_str(), *ms)).collect()
    }

    pub fn merge_old(&mut self, old: Vec<(String, i64)>, most: usize) {
        if old.is_empty() {
            return;
        }
        let mine = std::mem::take(&mut self.0);
        for (key, ms) in old {
            self.set(&key, ms, most);
        }
        for (key, ms) in mine {
            self.set(&key, ms, most);
        }
    }
}

pub fn player_key(player: &Player) -> String {
    let app = player.app.trim();
    if app.is_empty() { player.name.trim().to_lowercase() } else { app.to_lowercase() }
}

pub fn player_name(key: &str) -> &str {
    let file = key.rsplit(['\\', '/', '!']).next().unwrap_or(key);
    file.strip_suffix(".exe").filter(|name| !name.is_empty()).unwrap_or(file)
}

pub fn song_key(song: &Song) -> String {
    if song.title.is_empty() {
        return String::new();
    }
    format!("{}\u{1f}{}\u{1f}{}", song.title, song.artist, (song.duration_ms + 1_000) / 2_000)
}

pub fn is_browser(player: &Player) -> bool {
    let app = player.app.replace('/', "\\").to_lowercase();
    let leaf = app.rsplit(['\\', '!']).next().unwrap_or_default().trim();
    if app.contains("\\application\\app\\") || leaf.strip_suffix(".exe").unwrap_or(leaf) == "doubao" {
        return false;
    }
    player.browser || app.split(|c: char| !c.is_ascii_alphanumeric()).any(|part| BROWSERS.contains(&part))
}

pub fn lead(player: &Player, clock: Clock, adaptive: bool) -> i64 {
    let known = !player.app.trim().is_empty() || player.browser;
    match clock {
        Clock::Player if adaptive && known => {
            if is_browser(player) {
                BROWSER_MS
            } else {
                NATIVE_MS
            }
        }
        _ => 0,
    }
}

pub fn global(value: f64) -> i64 {
    if value.is_finite() { value.clamp(-GLOBAL_LIMIT_MS, GLOBAL_LIMIT_MS).round() as i64 } else { 0 }
}

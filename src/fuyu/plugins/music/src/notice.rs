use fuyu_contracts_media::media::{Can, Now, Player, Song};
use fuyu_plugin::Env;
use fuyu_plugin::view::{Banner, Button, IconSource};

use crate::Act;
use crate::control::Command;
use crate::players::{custom_id, same_player};

pub const REST_MS: u64 = 1_200;
const NOTHING_MS: u64 = 2_500;

#[derive(Debug, Default)]
pub struct Notice {
    primed: bool,
    last: Option<String>,
    turn: u64,
}

pub fn key(song: &Song) -> String {
    format!("{}\n{}", song.title, song.artist)
}

impl Notice {
    pub fn forget(&mut self) {
        self.primed = false;
        self.turn += 1;
    }

    pub fn follow(&mut self, now: &Now) -> Option<u64> {
        let key = now.song.as_ref().map(key);
        if !self.primed {
            self.primed = true;
            self.last = key;
            return None;
        }
        let playing = now.player.as_ref().is_some_and(|player| player.playing);
        if !playing || key.is_none() || key == self.last {
            return None;
        }
        self.last = key;
        self.turn += 1;
        Some(self.turn)
    }

    pub fn is_due(&self, turn: u64, now: &Now) -> bool {
        let playing = now.player.as_ref().is_some_and(|player| player.playing);
        turn == self.turn && playing && now.song.as_ref().map(key) == self.last
    }
}

pub fn wanted(player: &Player, env: &Env) -> bool {
    if !env.setting::<bool>("autoNotify") || (player.browser && !env.setting::<bool>("browsers")) {
        return false;
    }
    if env.setting::<String>("appMode") != "some" {
        return true;
    }
    let mac = env.system() == "macos";
    let bare = |text: &str| {
        let id = custom_id(text).unwrap_or_default();
        let cut = id.strip_suffix(".exe").or_else(|| id.strip_suffix(".app").filter(|_| mac));
        cut.map(str::to_owned).unwrap_or(id)
    };
    let (app, name) = (bare(&player.app), player.name.to_ascii_lowercase());
    let listed = env.setting::<Vec<String>>("apps");
    let names = |one: &str| {
        one.to_ascii_lowercase() == name || bare(one) == app || (mac && same_player(&player.app, one))
    };
    listed.iter().map(|one| one.trim()).filter(|one| !one.is_empty()).any(names)
}

fn body(song: &Song, content: &str) -> String {
    let parts: &[&str] = match content {
        "title" => &[],
        "title-artist-album" => &[&song.artist, &song.album],
        _ => &[&song.artist],
    };
    parts.iter().copied().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
}

pub fn buttons(can: Can, playing: bool, env: &Env) -> [Button; 3] {
    let (icon, name) = if playing { ("pause", "control.pause") } else { ("play", "control.play") };
    [
        Button::icon_only("skip-back", env.t("control.previous")).on(Act::Press(Command::Previous)).disabled(!can.previous),
        Button::icon_only(icon, env.t(name)).on(Act::Press(Command::PlayPause)).disabled(!can.play_pause),
        Button::icon_only("skip-forward", env.t("control.next")).on(Act::Press(Command::Next)).disabled(!can.next),
    ]
}

pub fn icon(cover: Option<u64>) -> IconSource {
    cover.map_or_else(|| IconSource::Name("music".to_owned()), |blob| IconSource::Asset(format!("blob:{blob}")))
}

pub fn banner(now: &Now, cover: Option<u64>, env: &Env) -> Banner {
    let icon = Some(icon(cover.filter(|_| now.song.is_some())));
    let Some(song) = &now.song else {
        return Banner::new().with_title(env.t("page.empty").to_owned()).with_icon(icon).with_ttl_ms(NOTHING_MS);
    };
    let playing = now.player.as_ref().is_some_and(|player| player.playing);
    let shows = env.setting::<bool>("showControls") && (now.can.play_pause || now.can.next || now.can.previous);
    let seconds = env.setting::<u64>("durationSec").clamp(1, 15);
    Banner::new()
        .with_title(song.title.clone())
        .with_body(body(song, &env.setting::<String>("content")))
        .with_icon(icon)
        .with_buttons(if shows { buttons(now.can, playing, env).into() } else { Vec::new() })
        .with_ttl_ms(seconds * 1_000)
}

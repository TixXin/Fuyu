use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Player {
    Music,
    Spotify,
}

impl Player {
    pub fn app(self) -> &'static str {
        match self {
            Self::Music => "Music",
            Self::Spotify => "Spotify",
        }
    }

    pub fn bundle_id(self) -> &'static str {
        match self {
            Self::Music => "com.apple.Music",
            Self::Spotify => "com.spotify.client",
        }
    }

    fn duration_seconds(self, raw: f64) -> f64 {
        match self {
            Self::Music => raw,
            Self::Spotify => raw / 1000.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub player: Player,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: i64,
    pub position_ms: i64,
}

fn osascript(script: &str) -> Option<String> {
    let output = Command::new("/usr/bin/osascript").arg("-e").arg(script).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim_end_matches('\n').to_string())
}

fn read_script(player: Player) -> String {
    let app = player.app();
    format!(
        "if application \"{app}\" is running then\n\
         tell application \"{app}\"\n\
         if player state is stopped then return \"\"\n\
         set t to current track\n\
         return (player state as text) & tab & (name of t) & tab & (artist of t) & tab & (album of t) & tab & (duration of t) & tab & (player position)\n\
         end tell\n\
         end if\n\
         return \"\""
    )
}

pub fn parse(player: Player, line: &str) -> Option<Track> {
    let parts: Vec<&str> = line.split('\t').collect();
    let [state, title, artist, album, duration, position] = parts.as_slice() else {
        return None;
    };
    let number = |text: &str| {
        text.trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && *value >= 0.0)
    };
    Some(Track {
        player,
        playing: state.trim() == "playing",
        title: title.to_string(),
        artist: artist.to_string(),
        album: album.to_string(),
        duration_ms: number(duration)
            .map(|raw| (player.duration_seconds(raw) * 1000.0) as i64)
            .unwrap_or(0),
        position_ms: number(position)
            .map(|seconds| (seconds * 1000.0) as i64)
            .unwrap_or(0),
    })
    .filter(|track| !track.title.is_empty())
}

pub fn read_now() -> Option<Track> {
    let tracks: Vec<Track> = [Player::Music, Player::Spotify]
        .into_iter()
        .filter_map(|player| osascript(&read_script(player)).and_then(|line| parse(player, &line)))
        .collect();
    tracks.iter().find(|track| track.playing).or(tracks.first()).cloned()
}

pub fn tell(player: Player, verb: &str) -> Result<(), String> {
    osascript(&format!("tell application \"{}\" to {verb}", player.app()))
        .map(|_| ())
        .ok_or_else(|| format!("{} did not accept the command.", player.app()))
}

#[cfg(test)]
mod tests {
    use super::{parse, Player};

    #[test]
    fn a_players_answer_becomes_a_track() {
        let Some(track) = parse(Player::Spotify, "playing\tSong\tSinger\tRecord\t215000\t12,5") else {
            panic!("expected Spotify track");
        };
        assert!(track.playing);
        assert_eq!((track.duration_ms, track.position_ms), (215_000, 12_500));
        let Some(music) = parse(Player::Music, "paused\tSong\tSinger\tRecord\t215.2\t3") else {
            panic!("expected Music track");
        };
        assert_eq!(music.duration_ms, 215_200);
        assert!(parse(Player::Music, "").is_none());
        assert!(parse(Player::Music, "paused\t\tSinger\tRecord\t1\t1").is_none());
    }
}

use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

pub(super) use fuyu_platform::macos::media_applescript::Track;
use fuyu_platform::macos::media_applescript::{read_now, tell};

const READ_EVERY: Duration = Duration::from_millis(900);

static LAST: Mutex<Option<(Instant, Option<Track>)>> = Mutex::new(None);

pub(super) fn current() -> Option<Track> {
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, track)) = last.as_ref().filter(|(at, _)| at.elapsed() < READ_EVERY) {
        return track.clone();
    }
    let track = read_now();
    *last = Some((Instant::now(), track.clone()));
    track
}

fn forget() {
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

pub(super) fn command(verb: &str) -> Result<(), String> {
    let player = current()
        .map(|track| track.player)
        .ok_or_else(|| "No media is currently playing.".to_string())?;
    forget();
    tell(player, verb)
}

pub(super) fn seek(position_ms: i64) -> Result<(), String> {
    command(&format!(
        "set player position to {:.3}",
        position_ms.max(0) as f64 / 1000.0
    ))
}

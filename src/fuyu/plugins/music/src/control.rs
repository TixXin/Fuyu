use std::sync::Arc;

use fuyu_contracts_media::media::Can;
use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_sound::media_session::{Key, Press, Seek, Target};
use serde::{Deserialize, Serialize};

use crate::source::Route;
use crate::uses::MediaSession;

pub const PLAY_HOLD_MS: u64 = 1_200;
pub const SKIP_HOLD_MS: u64 = 1_800;
pub const SEEK_HOLD_MS: u64 = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Command {
    PlayPause,
    Next,
    Previous,
    Seek(u64),
}

impl Command {
    pub fn allowed(self, can: Can) -> bool {
        match self {
            Self::PlayPause => can.play_pause,
            Self::Next => can.next,
            Self::Previous => can.previous,
            Self::Seek(_) => can.seek,
        }
    }

    pub fn hold_ms(self) -> u64 {
        match self {
            Self::PlayPause => PLAY_HOLD_MS,
            Self::Next | Self::Previous => SKIP_HOLD_MS,
            Self::Seek(_) => SEEK_HOLD_MS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Intent {
    pub id: String,
    pub playing: bool,
    pub until_ms: u64,
    pub skipped: Option<String>,
}

pub async fn give(sessions: Arc<dyn MediaSession>, route: Route, command: Command) -> Result<(), Failure> {
    let caller = Caller::default();
    match (route, command) {
        (Route::Session(id), Command::PlayPause) => sessions.play_pause(caller, Target::new().with_id(id)).await,
        (Route::Session(id), Command::Next) => sessions.next(caller, Target::new().with_id(id)).await,
        (Route::Session(id), Command::Previous) => sessions.previous(caller, Target::new().with_id(id)).await,
        (Route::Session(id), Command::Seek(position_ms)) => sessions.seek(caller, Seek::new(position_ms).with_id(id)).await,
        (Route::Keys, Command::PlayPause) => sessions.press(caller, Press::new(Key::PlayPause)).await,
        (Route::Keys, Command::Next) => sessions.press(caller, Press::new(Key::Next)).await,
        (Route::Keys, Command::Previous) => sessions.press(caller, Press::new(Key::Previous)).await,
        (Route::Keys, Command::Seek(_)) | (Route::Nothing, _) => {
            Err(Failure::new(Failure::UNSUPPORTED, "this player cannot be controlled"))
        }
    }
}

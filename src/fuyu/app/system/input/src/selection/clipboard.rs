use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use clipboard_win::raw;

use crate::clipboard::{Aside, Clipboard};

use super::{
    keys::{KeyState, KeyWatch},
    port::{Before, ClipboardPort, Source},
    target::{Front, Owners, Program},
    win,
};

const OPEN_ATTEMPTS: usize = 10;
const OPEN_PAUSE: Duration = Duration::from_millis(10);
const READ_BUDGET: Duration = Duration::from_millis(400);

fn open_patiently() -> Option<clipboard_win::Clipboard> {
    clipboard_win::Clipboard::new_attempts(1).ok().or_else(|| {
        (1..OPEN_ATTEMPTS).find_map(|_| {
            std::thread::sleep(OPEN_PAUSE);
            clipboard_win::Clipboard::new_attempts(1).ok()
        })
    })
}

fn read_open_text() -> Option<String> {
    let mut data = Vec::new();
    raw::get_string(&mut data).ok()?;
    String::from_utf8(data)
        .ok()
        .filter(|text| !text.trim().is_empty())
}

fn sequence_number() -> Option<u64> {
    raw::seq_num().map(|number| u64::from(number.get()))
}

fn read_key(key: u8) -> KeyState {
    let (is_down, was_pressed) = win::key_state(key);
    KeyState {
        is_down,
        was_pressed,
    }
}

pub struct SystemClipboard {
    front: Front,
    program: Program,
    takes_unrecorded: bool,
    owners: Arc<Mutex<Owners>>,
    clipboard: Option<Clipboard>,
    keys: Option<KeyWatch>,
    has_left: bool,
}

impl SystemClipboard {
    pub fn new(
        front: Front,
        program: Program,
        takes_unrecorded: bool,
        owners: Arc<Mutex<Owners>>,
        clipboard: Option<Clipboard>,
    ) -> Self {
        Self {
            front,
            program,
            takes_unrecorded,
            owners,
            clipboard,
            keys: None,
            has_left: false,
        }
    }
}

fn unreadable() -> Before<Arc<Aside>> {
    Before {
        original: None,
        private: true,
        saved: None,
        version: None,
    }
}

impl ClipboardPort for SystemClipboard {
    type Saved = Arc<Aside>;

    fn before(&mut self) -> Before<Arc<Aside>> {
        if !win::owner_answers(READ_BUDGET) {
            return unreadable();
        }
        let private = self.is_private();
        let original = self.text();
        let saved = self.snapshot();
        Before {
            original,
            private,
            saved,
            version: sequence_number(),
        }
    }

    fn before_again(&mut self, held: &Arc<Aside>, version: u64) -> Option<Before<Arc<Aside>>> {
        if !win::owner_answers(READ_BUDGET) {
            return None;
        }
        let private = self.is_private();
        let original = self.text();
        match held.retake(version) {
            Ok(true) => Some(Before {
                original,
                private,
                saved: Some(Arc::clone(held)),
                version: sequence_number(),
            }),
            Ok(false) => None,
            Err(error) => {
                eprintln!("failed to save what was copied meanwhile: {error:?}");
                None
            }
        }
    }

    fn snapshot(&mut self) -> Option<Arc<Aside>> {
        match self.clipboard.as_ref()?.set_aside() {
            Ok(aside) => Some(Arc::new(aside)),
            Err(error) => {
                eprintln!("failed to set the clipboard aside: {error:?}");
                None
            }
        }
    }

    fn text(&mut self) -> Option<String> {
        let _open = open_patiently()?;
        read_open_text()
    }

    fn is_private(&mut self) -> bool {
        win::is_marked_private(open_patiently)
    }

    fn may_use_unrecorded(&mut self) -> bool {
        self.takes_unrecorded
            && self.source() == Source::Target
            && win::is_only_kept_out_of_history(open_patiently)
    }

    fn source(&mut self) -> Source {
        if win::clipboard_is_empty() {
            return Source::Cleared;
        }
        match win::clipboard_owner() {
            None => Source::Unowned,
            Some(process) if win::owns(self.front, process) => Source::Target,
            Some(_) => Source::Other,
        }
    }

    fn target_left_owner(&mut self) {
        self.owners
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remember(self.program.path.clone());
    }

    fn has_target_left_owner(&mut self) -> bool {
        self.owners
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .has(&self.program.path)
    }

    fn keys_sent(&mut self) {
        self.keys = Some(KeyWatch::start(read_key));
    }

    fn user_acted(&mut self) -> Option<bool> {
        let has_pressed = self.keys.as_mut()?.has_pressed(read_key);
        let has_left = win::has_been_left(self.front);
        self.has_left |= has_left == Some(true);
        if has_pressed || self.has_left {
            return Some(true);
        }
        has_left
    }

    fn put_back(&mut self, saved: &Arc<Aside>) -> Result<(), String> {
        self.put_back_over(saved, None).map(|_| ())
    }

    fn put_back_over(&mut self, saved: &Arc<Aside>, version: Option<u64>) -> Result<bool, String> {
        saved
            .put_back(version)
            .map_err(|error| format!("{error:?}"))
    }

    fn version(&mut self) -> Option<u64> {
        sequence_number()
    }
}

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use clipboard_win::raw;

use super::{
    Hush,
    formats::{Format, Saved, collect, marked_private, settled},
    keys::{KeyState, KeyWatch},
    port::{Before, CAPTURE_HUSH, ClipboardPort, LATE_COPY_HUSH, Source},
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

fn read_format(id: u32) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    raw::get_vec(id, &mut data).ok().map(|_| data)
}

fn read_open_text() -> Option<String> {
    let mut data = Vec::new();
    raw::get_string(&mut data).ok()?;
    String::from_utf8(data)
        .ok()
        .filter(|text| !text.trim().is_empty())
}

fn sequence_number() -> Option<u32> {
    raw::seq_num().map(std::num::NonZeroU32::get)
}

#[derive(Default)]
struct Reading {
    started: Option<Instant>,
}

impl Reading {
    fn take(&mut self) -> Option<Before<Saved>> {
        let _open = open_patiently()?;
        let started = *self.started.get_or_insert_with(Instant::now);
        let is_late = || !win::owner_answers(READ_BUDGET.saturating_sub(started.elapsed()));
        if is_late() {
            return None;
        }
        let formats: Vec<Format> = raw::EnumFormats::new()
            .map(|id| Format {
                id,
                name: raw::format_name_big(id),
            })
            .collect();
        let private = marked_private(&formats, read_format);
        if is_late() {
            return None;
        }
        let original = read_open_text();
        let saved = collect(&formats, read_format, |_| is_late());
        Some(Before {
            original,
            private,
            saved,
            version: sequence_number(),
        })
    }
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
    hush: Hush,
    keys: Option<KeyWatch>,
    has_left: bool,
}

impl SystemClipboard {
    pub fn new(
        front: Front,
        program: Program,
        takes_unrecorded: bool,
        owners: Arc<Mutex<Owners>>,
        hush: Hush,
    ) -> Self {
        Self {
            front,
            program,
            takes_unrecorded,
            owners,
            hush,
            keys: None,
            has_left: false,
        }
    }
}

impl ClipboardPort for SystemClipboard {
    type Saved = Saved;

    fn before(&mut self) -> Before<Saved> {
        let mut reading = Reading::default();
        settled(|| reading.take(), sequence_number)
    }

    fn snapshot(&mut self) -> Option<Saved> {
        self.before().saved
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

    fn put_back(&mut self, saved: &Saved) -> Result<(), String> {
        self.put_back_over(saved, None).map(|_| ())
    }

    fn put_back_over(&mut self, saved: &Saved, version: Option<u32>) -> Result<bool, String> {
        let _open = open_patiently().ok_or_else(|| "the clipboard is in use".to_owned())?;
        if version.is_some() && sequence_number() != version {
            return Ok(false);
        }
        (self.hush)(CAPTURE_HUSH);
        raw::empty().map_err(|error| error.to_string())?;
        for (id, data) in saved {
            if let Err(error) = raw::set_without_clear(*id, data) {
                eprintln!("failed to restore clipboard format {id}: {error}");
            }
        }
        Ok(true)
    }

    fn version(&mut self) -> Option<u32> {
        sequence_number()
    }

    fn keep_out_of_history(&mut self) {
        (self.hush)(CAPTURE_HUSH);
    }

    fn keep_late_copy_out_of_history(&mut self) {
        (self.hush)(LATE_COPY_HUSH);
    }
}

use std::path::Path;

use fuyu_base::user_error::UserError;
use serde::Serialize;

use super::pacing::TICKS_PER_SECOND;

pub const CHECK_EVERY: i64 = TICKS_PER_SECOND / 2;
const MEGABYTE: u64 = 1024 * 1024;
const KEEP_FREE: u64 = 200 * MEGABYTE;
const START_FREE: u64 = 300 * MEGABYTE;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EarlyStop {
    DiskFull,
    DisplayChanged,
}

type Size = (u32, u32);

pub struct Watch {
    next: Option<i64>,
    screen: Option<Size>,
}

impl Watch {
    pub fn new(screen: Option<Size>) -> Self {
        Self { next: None, screen }
    }

    pub fn check(&mut self, now: i64, screen: impl FnOnce() -> Option<Size>, free: impl FnOnce() -> Option<u64>) -> Option<EarlyStop> {
        if self.next.is_some_and(|next| now < next) {
            return None;
        }
        self.next = Some(now + CHECK_EVERY);
        if self.screen.is_some() && screen() != self.screen {
            return Some(EarlyStop::DisplayChanged);
        }
        free().filter(|free| *free < KEEP_FREE).map(|_| EarlyStop::DiskFull)
    }
}

#[cfg(windows)]
fn free_bytes(folder: &Path) -> Option<u64> {
    fuyu_platform::win32::disk_space::free_bytes(folder)
}

#[cfg(target_os = "macos")]
fn free_bytes(folder: &Path) -> Option<u64> {
    fuyu_platform::macos::volume::free_bytes(folder)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn free_bytes(_folder: &Path) -> Option<u64> {
    None
}

pub fn room(video: &Path, gif: Option<&Path>) -> Option<u64> {
    [Some(video), gif].into_iter().flatten().filter_map(Path::parent).filter_map(free_bytes).min()
}

pub fn check_room(free: Option<u64>) -> Result<(), UserError> {
    if free.is_some_and(|free| free < START_FREE) {
        return Err(UserError::new("recording.diskFull", "There is not enough free disk space to record.").arg("megabytes", START_FREE / MEGABYTE));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Option<Size> = Some((1920, 1080));

    #[test]
    fn a_recording_ends_while_there_is_still_room_to_close_the_file() {
        let mut watch = Watch::new(SCREEN);
        assert_eq!(watch.check(0, || SCREEN, || Some(KEEP_FREE)), None);
        assert_eq!(watch.check(CHECK_EVERY, || SCREEN, || Some(KEEP_FREE - 1)), Some(EarlyStop::DiskFull));
    }

    #[test]
    fn a_recording_ends_when_its_screen_is_unplugged_or_changes_size() {
        for now in [None, Some((1280, 720)), Some((1080, 1920))] {
            let mut watch = Watch::new(SCREEN);
            assert_eq!(watch.check(0, || SCREEN, || None), None);
            assert_eq!(watch.check(CHECK_EVERY, || now, || None), Some(EarlyStop::DisplayChanged));
        }
    }

    #[test]
    fn a_screen_that_was_never_measured_does_not_end_the_recording() {
        assert_eq!(Watch::new(None).check(0, || None, || None), None);
    }

    #[test]
    fn a_disk_that_does_not_say_how_full_it_is_does_not_end_the_recording() {
        assert_eq!(Watch::new(SCREEN).check(0, || SCREEN, || None), None);
    }

    #[test]
    fn the_disk_is_asked_only_twice_a_second() {
        let mut watch = Watch::new(SCREEN);
        let mut asked = 0;
        for now in 0..100 {
            watch.check(now * TICKS_PER_SECOND / 100, || SCREEN, || {
                asked += 1;
                None
            });
        }
        assert_eq!(asked, 2);
    }

    #[test]
    fn a_recording_does_not_start_without_room_for_it() {
        assert_eq!(check_room(Some(START_FREE - 1)).unwrap_err().code(), "recording.diskFull");
        assert_eq!(check_room(Some(START_FREE)), Ok(()));
        assert_eq!(check_room(None), Ok(()));
    }
}

use std::path::Path;

use app_system_base::store::{self, Loaded};

const SOON: i64 = 600_000;
const DAY: i64 = 86_400_000;
const SAFE_AT: usize = 3;
const STOP_AT: usize = 4;
const STOP_AT_A_DAY: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Usual,
    Reopened,
    Safe,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    Open,
    Safe,
    Ask,
}

fn next(past: &[i64], now: i64) -> Next {
    let within = |span: i64| past.iter().filter(|at| (0..span).contains(&(now - **at))).count();
    match within(SOON) {
        soon if soon >= STOP_AT || within(DAY) >= STOP_AT_A_DAY => Next::Ask,
        SAFE_AT.. => Next::Safe,
        _ => Next::Open,
    }
}

pub fn count(file: &Path, now: i64) -> Next {
    let (mut past, known) = match store::load::<Vec<i64>>(file) {
        Loaded::Missing => (Vec::new(), true),
        Loaded::Ready(past) | Loaded::Restored(past) => (past, true),
        Loaded::Damaged | Loaded::Unreadable(_) => (Vec::new(), false),
    };
    past.retain(|at| (0..DAY).contains(&(now - *at)));
    past.push(now);
    let saved = store::save(file, &past);
    if let Err(error) = &saved {
        log::warn!("the crash count is not saved: {error:?}");
    }
    match next(&past, now) {
        Next::Open if !known || saved.is_err() => Next::Safe,
        next => next,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 100 * DAY;

    #[test]
    fn crashes_open_then_safe_then_ask() {
        assert_eq!(next(&[NOW], NOW), Next::Open);
        assert_eq!(next(&[NOW - 1000, NOW], NOW), Next::Open);
        assert_eq!(next(&[NOW - 2000, NOW - 1000, NOW], NOW), Next::Safe);
        assert_eq!(next(&[NOW - 3000, NOW - 2000, NOW - 1000, NOW], NOW), Next::Ask);
        assert_eq!(next(&[NOW - SOON, NOW - SOON - 1, NOW - 1000, NOW], NOW), Next::Open);
    }

    #[test]
    fn a_slow_loop_stops_within_a_day() {
        let past = (0..10).map(|at| NOW + at * DAY / 24).collect::<Vec<_>>();
        assert_eq!(next(&past[..9], past[8]), Next::Open);
        assert_eq!(next(&past, past[9]), Next::Ask);
    }

    #[test]
    fn the_count_lives_in_a_file_and_a_clock_set_back_starts_over() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("crashes.json");
        assert_eq!(count(&file, NOW), Next::Open);
        assert_eq!(count(&file, NOW + 1), Next::Open);
        assert_eq!(count(&file, NOW + 2), Next::Safe);
        assert_eq!(count(&file, NOW + 3), Next::Ask);
        assert_eq!(count(&file, NOW - DAY), Next::Open);
    }

    #[test]
    fn a_count_nobody_can_read_opens_carefully() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("crashes.json");
        std::fs::write(&file, "{").unwrap();
        assert_eq!(count(&file, NOW), Next::Safe);
        assert_eq!(count(&file, NOW + 1), Next::Open);
    }
}

use std::{fs::File, path::Path, time::Duration};

use app_system_base::store::{self, Loaded};

use crate::{
    places::Places,
    single::{self, Turn},
    start::Asks,
};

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

pub struct Verdict {
    pub next: Next,
    pub wait: Duration,
}

fn wait(past: &[i64], now: i64) -> Duration {
    match past.iter().filter(|at| (0..SOON).contains(&(now - **at))).count() {
        0 | 1 => Duration::ZERO,
        2 => Duration::from_secs(1),
        3 => Duration::from_secs(4),
        _ => Duration::from_secs(15),
    }
}

fn next(past: &[i64], now: i64) -> Next {
    let within = |span: i64| past.iter().filter(|at| (0..span).contains(&(now - **at))).count();
    match within(SOON) {
        soon if soon >= STOP_AT || within(DAY) >= STOP_AT_A_DAY => Next::Ask,
        SAFE_AT.. => Next::Safe,
        _ => Next::Open,
    }
}

pub fn count(file: &Path, now: i64) -> Verdict {
    let (mut past, readable) = match store::load::<Vec<i64>>(file) {
        Loaded::Missing => (Vec::new(), true),
        Loaded::Ready(past) | Loaded::Restored(past) => (past, true),
        Loaded::Damaged => (vec![now; SAFE_AT - 1], true),
        Loaded::Unreadable(error) => {
            log::warn!("the crash count cannot be read: {error:?}");
            (Vec::new(), false)
        }
    };
    past.retain(|at| (0..DAY).contains(&(now - *at)));
    past.push(now);
    let saved = store::save(file, &past);
    if let Err(error) = &saved {
        log::warn!("the crash count is not saved: {error:?}");
    }
    let next = if readable && saved.is_ok() { next(&past, now) } else { Next::Ask };
    Verdict { next, wait: wait(&past, now) }
}

pub fn ask_first(places: &Places, turn: File, patience: Duration, ask: impl FnOnce() -> bool) -> Option<File> {
    drop(turn);
    if !ask() {
        log::info!("the user left it closed");
        return None;
    }
    match single::take_turn(places, Some(&Asks::default()), patience) {
        Ok(Turn::Mine(turn)) => Some(turn),
        other => {
            log::info!("somebody opened Fuyu meanwhile: {other:?}");
            None
        }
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

    fn counted(file: &Path, now: i64) -> Next {
        count(file, now).next
    }

    #[test]
    fn the_count_lives_in_a_file_and_a_clock_set_back_starts_over() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("crashes.json");
        let verdicts = (0..4).map(|at| count(&file, NOW + at)).collect::<Vec<_>>();
        assert_eq!(verdicts.iter().map(|verdict| &verdict.next).collect::<Vec<_>>(), [&Next::Open, &Next::Open, &Next::Safe, &Next::Ask]);
        assert!(verdicts.is_sorted_by(|one, other| one.wait < other.wait), "each time it waits longer");
        assert_eq!(counted(&file, NOW - DAY), Next::Open);
    }

    #[test]
    fn a_damaged_count_opens_in_safe_mode_and_then_asks() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("crashes.json");
        std::fs::write(&file, "{").unwrap();
        assert_eq!(counted(&file, NOW), Next::Safe);
        assert_eq!(counted(&file, NOW + 1), Next::Ask);
    }

    #[test]
    fn a_count_that_cannot_be_kept_always_asks() {
        let folder = tempfile::tempdir().unwrap();
        let blocked = folder.path().join("blocked");
        std::fs::write(&blocked, "").unwrap();
        for at in 0..3 {
            assert_eq!(counted(&blocked.join("crashes.json"), NOW + at), Next::Ask);
            assert_eq!(counted(folder.path(), NOW + at), Next::Ask);
        }
    }

    #[test]
    fn a_yes_that_comes_after_the_user_opened_it_opens_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().to_path_buf(), plugins: None };
        let turn = || match single::take_turn(&places, None, Duration::ZERO).unwrap() {
            Turn::Mine(turn) => turn,
            other => panic!("{other:?}"),
        };
        let patience = Duration::from_millis(100);
        assert!(ask_first(&places, turn(), patience, || false).is_none());
        assert!(ask_first(&places, turn(), patience, || true).is_some());
        let mut opened = None;
        let yes = ask_first(&places, turn(), patience, || {
            opened = Some(turn());
            true
        });
        assert!(yes.is_none() && opened.is_some());
    }
}

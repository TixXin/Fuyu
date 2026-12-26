use std::{fs::File, path::Path, time::Duration};

use app_shell_settings::{Level, Safe};
use app_system_base::store::{self, Loaded};

use crate::{
    places::Places,
    single::{self, Turn},
    start::Asks,
};

const SOON: i64 = 600_000;
const DAY: i64 = 86_400_000;
const OFFICIAL_AT: usize = 2;
const NOTHING_AT: usize = 3;
const STOP_AT: usize = 5;
const STOP_AT_A_DAY: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Usual,
    Reopened,
    Safe(Safe),
}

impl Mood {
    pub fn level(self) -> Option<Level> {
        match self {
            Self::Safe(safe) => Some(safe.level),
            Self::Usual | Self::Reopened => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    Open,
    Safe(Level),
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
        NOTHING_AT.. => Next::Safe(Level::Nothing),
        OFFICIAL_AT => Next::Safe(Level::Official),
        _ => Next::Open,
    }
}

impl Verdict {
    pub fn mood(&self, asked: Option<Level>) -> Mood {
        let counted = match self.next {
            Next::Open => None,
            Next::Safe(level) => Some(level),
            Next::Ask => Some(Level::Nothing),
        };
        asked.max(counted).map_or(Mood::Reopened, |level| Mood::Safe(Safe { level, crashed: counted.is_some() }))
    }
}

pub fn count(file: &Path, now: i64) -> Verdict {
    let mut past = match store::load::<Vec<i64>>(file) {
        Loaded::Missing => Vec::new(),
        Loaded::Ready(past) | Loaded::Restored(past) => past,
        Loaded::Damaged => vec![now; STOP_AT - 2],
        Loaded::Unreadable(error) => {
            log::warn!("the crash count cannot be read: {error:?}");
            return Verdict { next: Next::Ask, wait: Duration::ZERO };
        }
    };
    past.retain(|at| (0..DAY).contains(&(now - *at)));
    past.push(now);
    let saved = store::save(file, &past);
    if let Err(error) = &saved {
        log::warn!("the crash count is not saved: {error:?}");
    }
    let next = if saved.is_ok() { next(&past, now) } else { Next::Ask };
    Verdict { next, wait: wait(&past, now) }
}

pub fn ask_first(places: &Places, turn: File, asks: &Asks, patience: Duration, ask: impl FnOnce() -> bool) -> Option<File> {
    drop(turn);
    if !ask() {
        log::info!("the user left it closed");
        return None;
    }
    match single::take_turn(places, Some(asks), patience) {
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
    const OFFICIAL: Next = Next::Safe(Level::Official);
    const NOTHING: Next = Next::Safe(Level::Nothing);

    #[test]
    fn every_crash_soon_after_the_last_turns_more_off_and_then_asks() {
        let past: Vec<i64> = (0..6).map(|at| NOW - 5000 + at * 1000).collect();
        let nexts: Vec<Next> = (1..=6).map(|crashes| next(&past[6 - crashes..], NOW)).collect();
        assert_eq!(nexts, [Next::Open, OFFICIAL, NOTHING, NOTHING, Next::Ask, Next::Ask]);
        assert_eq!(next(&[NOW - SOON, NOW], NOW), Next::Open);
        assert_eq!(next(&[NOW - SOON + 1, NOW], NOW), OFFICIAL);
    }

    #[test]
    fn the_stricter_of_what_was_asked_and_what_was_counted_wins() {
        let mood = |next, asked| Verdict { next, wait: Duration::ZERO }.mood(asked);
        let safe = |level, crashed| Mood::Safe(Safe { level, crashed });
        assert_eq!(mood(Next::Open, None), Mood::Reopened);
        assert_eq!(mood(Next::Open, Some(Level::Official)), safe(Level::Official, false));
        assert_eq!(mood(OFFICIAL, None), safe(Level::Official, true));
        assert_eq!(mood(OFFICIAL, Some(Level::Nothing)), safe(Level::Nothing, true));
        assert_eq!(mood(NOTHING, Some(Level::Official)), safe(Level::Nothing, true));
        assert_eq!(mood(Next::Ask, None), safe(Level::Nothing, true));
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
        let verdicts = (0..5).map(|at| count(&file, NOW + at)).collect::<Vec<_>>();
        assert_eq!(verdicts.iter().map(|verdict| &verdict.next).collect::<Vec<_>>(), [&Next::Open, &OFFICIAL, &NOTHING, &NOTHING, &Next::Ask]);
        assert!(verdicts[..4].is_sorted_by(|one, other| one.wait < other.wait), "each time it waits longer");
        assert_eq!(counted(&file, NOW - DAY), Next::Open);
    }

    #[test]
    fn a_damaged_count_opens_in_safe_mode_and_then_asks() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("crashes.json");
        std::fs::write(&file, "{").unwrap();
        assert_eq!(counted(&file, NOW), NOTHING);
        assert_eq!(counted(&file, NOW + 1), Next::Ask);
    }

    #[test]
    fn an_unreadable_crash_history_is_not_replaced_with_a_new_count() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("crashes.json");
        let backup = folder.path().join("crashes.json.bak");
        std::fs::create_dir(&backup).unwrap();
        assert_eq!(counted(&file, NOW), Next::Ask);
        assert!(!file.exists());
        std::fs::remove_dir(&backup).unwrap();
        store::save(&backup, &[NOW, NOW]).unwrap();
        assert_eq!(counted(&file, NOW + 1), NOTHING);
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
        let asks = Asks::default();
        assert!(ask_first(&places, turn(), &asks, patience, || false).is_none());
        assert!(ask_first(&places, turn(), &asks, patience, || true).is_some());
        let mut opened = None;
        let yes = ask_first(&places, turn(), &asks, patience, || {
            opened = Some(turn());
            true
        });
        assert!(yes.is_none() && opened.is_some());
    }
}

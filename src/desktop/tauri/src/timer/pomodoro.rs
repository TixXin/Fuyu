use std::path::Path;

use serde::{Deserialize, Serialize};

pub(crate) const FILE_NAME: &str = "pomodoro.json";
const ANNOUNCE_WITHIN_MS: i64 = 10 * 60_000;
const KEPT: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PomodoroRound {
    pub(super) ends_at: i64,
    pub(super) minutes: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Pomodoro {
    run: Option<PomodoroRound>,
    finished: Vec<PomodoroRound>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Finished {
    pub(super) round: PomodoroRound,
    pub(super) announce: bool,
}

impl Pomodoro {
    pub(super) const fn new() -> Self {
        Self { run: None, finished: Vec::new() }
    }

    pub(super) fn ends_at(&self) -> Option<i64> {
        self.run.as_ref().map(|run| run.ends_at)
    }

    pub(super) fn finished(&self) -> &[PomodoroRound] {
        &self.finished
    }

    pub(super) fn report(&mut self, run: Option<PomodoroRound>) -> bool {
        let done = run.as_ref().is_some_and(|run| self.finished.contains(run));
        if done || self.run == run {
            return false;
        }
        self.run = run;
        true
    }

    pub(super) fn settle(&mut self, now: i64) -> Option<Finished> {
        let round = self.run.take_if(|run| run.ends_at <= now)?;
        self.finished.push(round.clone());
        if self.finished.len() > KEPT {
            self.finished.remove(0);
        }
        Some(Finished { announce: now - round.ends_at <= ANNOUNCE_WITHIN_MS, round })
    }

    pub(super) fn recorded(&mut self, ends_at: &[i64]) -> bool {
        let before = self.finished.len();
        self.finished.retain(|round| !ends_at.contains(&round.ends_at));
        self.finished.len() != before
    }
}

pub(super) fn load(home: &Path) -> Pomodoro {
    std::fs::read_to_string(home.join(FILE_NAME)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

pub(super) fn save(home: &Path, pomodoro: &Pomodoro) -> Result<(), String> {
    let text = serde_json::to_string(pomodoro).map_err(|error| error.to_string())?;
    crate::fs_write::replace_file(&home.join(FILE_NAME), text.as_bytes()).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::{load, save, Finished, Pomodoro, PomodoroRound, ANNOUNCE_WITHIN_MS, FILE_NAME};

    fn round(ends_at: i64) -> PomodoroRound {
        PomodoroRound { ends_at, minutes: 25 }
    }

    #[test]
    fn a_round_finishes_once_and_waits_until_a_page_has_recorded_it() {
        let mut pomodoro = Pomodoro::new();
        assert!(pomodoro.report(Some(round(1_000))));
        assert!(!pomodoro.report(Some(round(1_000))));
        assert_eq!(pomodoro.settle(999), None);
        assert_eq!(pomodoro.settle(1_000), Some(Finished { round: round(1_000), announce: true }));
        assert_eq!(pomodoro.settle(2_000), None);
        assert!(!pomodoro.report(Some(round(1_000))), "a page that has not recorded it yet must not start it again");
        assert_eq!(pomodoro.finished(), [round(1_000)]);
        assert!(!pomodoro.recorded(&[5]));
        assert!(pomodoro.recorded(&[1_000]));
        assert!(pomodoro.finished().is_empty());
    }

    #[test]
    fn pausing_stops_it_and_one_that_ended_long_ago_is_recorded_without_a_notice() {
        let mut pomodoro = Pomodoro::new();
        pomodoro.report(Some(round(1_000)));
        assert!(pomodoro.report(None));
        assert_eq!(pomodoro.settle(5_000), None);
        pomodoro.report(Some(round(1_000)));
        assert!(!pomodoro.settle(1_001 + ANNOUNCE_WITHIN_MS).unwrap().announce);
        assert_eq!(pomodoro.finished().len(), 1);
    }

    #[test]
    fn a_running_round_and_unrecorded_ones_survive_a_restart() {
        let home = std::env::temp_dir().join(format!("fuyu-pomodoro-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        assert_eq!(load(&home), Pomodoro::new());
        let mut pomodoro = Pomodoro::new();
        pomodoro.report(Some(round(1_000)));
        pomodoro.settle(1_000);
        pomodoro.report(Some(round(9_000)));
        save(&home, &pomodoro).unwrap();
        assert_eq!(load(&home), pomodoro);
        std::fs::write(home.join(FILE_NAME), "{").unwrap();
        assert_eq!(load(&home), Pomodoro::new());
        let _ = std::fs::remove_dir_all(&home);
    }
}

use std::path::Path;

use serde::{Deserialize, Serialize};

pub(crate) const FILE_NAME: &str = "notice-pause.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PauseChoice {
    Hour,
    Morning,
    Always,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NoticePause {
    choice: PauseChoice,
    until: Option<i64>,
}

impl NoticePause {
    pub(crate) fn active(&self, now: i64) -> bool {
        match self.choice {
            PauseChoice::Always => true,
            PauseChoice::Hour | PauseChoice::Morning => self.until.is_some_and(|until| until > now),
        }
    }

    pub(crate) fn ends_at(&self) -> Option<i64> {
        self.until.filter(|_| self.choice != PauseChoice::Always)
    }
}

pub(crate) fn load(home: &Path) -> Option<NoticePause> {
    serde_json::from_str(&std::fs::read_to_string(home.join(FILE_NAME)).ok()?).ok()
}

pub(crate) fn save(home: &Path, pause: Option<&NoticePause>) -> Result<(), String> {
    let path = home.join(FILE_NAME);
    match pause {
        Some(pause) => {
            let text = serde_json::to_string(pause).map_err(|error| error.to_string())?;
            crate::fs_write::replace_file(&path, text.as_bytes()).map_err(|error| error.to_string())
        }
        None => match std::fs::remove_file(&path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{load, save, NoticePause, FILE_NAME};

    fn pause(text: &str) -> NoticePause {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn a_timed_pause_ends_and_an_open_one_does_not() {
        let hour = pause(r#"{"choice":"hour","until":1000}"#);
        assert!(hour.active(999));
        assert!(!hour.active(1000));
        assert_eq!(hour.ends_at(), Some(1000));
        assert!(!pause(r#"{"choice":"morning","until":null}"#).active(0));
        let always = pause(r#"{"choice":"always","until":null}"#);
        assert!(always.active(i64::MAX));
        assert_eq!(always.ends_at(), None);
    }

    #[test]
    fn the_pause_survives_a_restart_and_a_damaged_file_means_no_pause() {
        let home = std::env::temp_dir().join(format!("fuyu-notice-pause-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        assert_eq!(load(&home), None);
        save(&home, None).unwrap();
        let hour = pause(r#"{"choice":"hour","until":1000}"#);
        save(&home, Some(&hour)).unwrap();
        assert_eq!(load(&home), Some(hour));
        std::fs::write(home.join(FILE_NAME), "{").unwrap();
        assert_eq!(load(&home), None);
        save(&home, None).unwrap();
        assert!(!home.join(FILE_NAME).exists());
        let _ = std::fs::remove_dir_all(&home);
    }
}

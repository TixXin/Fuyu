#[path = "snapshot.rs"]
mod snapshot;

use app_kernel::Preferences;
use serde_json::{Map, Value};

use self::ThemeError::{ChangedAfterWrite, Conflict, InvalidData, Unavailable, WriteFailed};
use super::{Desk, ISLAND, LOOK};
pub(crate) use snapshot::Dress;
pub use snapshot::ThemeSnapshot;

type Fields = Map<String, Value>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeError {
    Unavailable,
    InvalidData,
    InvalidPreset,
    Conflict,
    WriteFailed,
    ChangedAfterWrite,
}

pub struct ThemeRequest {
    original: ThemeSnapshot,
    dress: Dress,
}

pub enum ThemeSave {
    Saved(ThemeUndo),
    Unchanged,
    Undone,
}

#[must_use]
pub struct ThemeReceipt {
    pub result: Result<ThemeSave, ThemeError>,
    pub latest: Result<ThemeSnapshot, ThemeError>,
}

impl ThemeReceipt {
    pub(crate) fn unavailable() -> Self {
        Self { result: Err(Unavailable), latest: Err(Unavailable) }
    }
}

pub struct ThemeUndo {
    kept: Preferences,
    dress: Dress,
    before: Fields,
    after: Fields,
    created: Vec<&'static str>,
}

fn read(kept: &Preferences) -> Result<ThemeSnapshot, ThemeError> {
    kept.edit(|parts| Ok(ThemeSnapshot::read(parts))).map_err(|_| InvalidData)?
}

impl Desk {
    pub fn read_theme(&self) -> Result<ThemeSnapshot, ThemeError> {
        read(&self.kept)
    }

    pub fn edit_theme(&self, request: ThemeRequest) -> ThemeReceipt {
        let ThemeRequest { original, dress } = request;
        let before = original.selected(dress);
        let after = match original.proposed(dress) {
            Ok(fields) => fields,
            Err(error) => return ThemeReceipt { result: Err(error), latest: self.read_theme() },
        };
        let written = write(&self.kept, dress, &before, &after, &[]);
        let latest = self.read_theme();
        let result = written.and_then(|created| {
            if before == after {
                return match &latest {
                    Ok(now) if now.matches(dress, &before) => Ok(ThemeSave::Unchanged),
                    Ok(_) => Err(Conflict),
                    Err(error) => Err(*error),
                };
            }
            let undo = ThemeUndo { kept: self.kept.clone(), dress, before, after, created };
            if !latest.as_ref().is_ok_and(|now| undo.is_current(now)) {
                return Err(ChangedAfterWrite);
            }
            Ok(ThemeSave::Saved(undo))
        });
        ThemeReceipt { result, latest }
    }
}

impl ThemeUndo {
    pub fn is_current(&self, latest: &ThemeSnapshot) -> bool {
        latest.matches(self.dress, &self.after)
    }

    pub fn undo(self) -> ThemeReceipt {
        let written = write(&self.kept, self.dress, &self.after, &self.before, &self.created);
        let latest = read(&self.kept);
        let result = written.and_then(|_| {
            if latest.as_ref().is_ok_and(|now| now.matches(self.dress, &self.before)) {
                Ok(ThemeSave::Undone)
            } else {
                Err(ChangedAfterWrite)
            }
        });
        ThemeReceipt { result, latest }
    }
}

fn write(
    kept: &Preferences,
    dress: Dress,
    before: &Fields,
    after: &Fields,
    remove_empty: &[&'static str],
) -> Result<Vec<&'static str>, ThemeError> {
    kept.edit(|parts| {
        let current = match ThemeSnapshot::read(parts) {
            Ok(current) => current,
            Err(error) => return Ok(Err(error)),
        };
        if !current.matches(dress, before) {
            return Ok(Err(Conflict));
        }
        let missing = [LOOK, ISLAND].map(|part| !parts.contains_key(part));
        snapshot::replace(parts, dress, before, after)?;
        for part in remove_empty {
            if parts.get(*part).and_then(Value::as_object).is_some_and(Fields::is_empty) {
                parts.remove(*part);
            }
        }
        let created = [LOOK, ISLAND].into_iter().zip(missing)
            .filter_map(|(part, absent)| (absent && parts.contains_key(part)).then_some(part)).collect();
        Ok(Ok(created))
    }).map_err(|_| WriteFailed)?
}

#[cfg(test)]
mod tests {
    use app_shell_core::settings::{Face, PRESETS};
    use serde_json::json;

    use super::*;
    use crate::Source;

    fn preset(id: &str) -> Dress {
        Dress::Colors(PRESETS.iter().find(|preset| preset.id == id).expect("preset"))
    }

    fn setup(look: Value) -> (tempfile::TempDir, Preferences, Desk) {
        let home = tempfile::tempdir().unwrap();
        let kept = Preferences::open(home.path().join("settings.json")).0;
        kept.set(LOOK, &look).unwrap();
        let desk = Desk::new(kept.clone());
        (home, kept, desk)
    }

    #[test]
    fn switching_themes_keeps_a_chosen_font_and_clears_default_keys() {
        let (_home, kept, desk) = setup(json!({"font": "Alimama FangYuanTi VF"}));
        let initial = desk.read_theme().unwrap();
        assert!(initial.wears(preset("obsidian")));
        let paper = desk.edit_theme(initial.request(preset("paper")));
        let Ok(ThemeSave::Saved(undo_paper)) = paper.result else { panic!("save paper") };
        let after_paper = paper.latest.unwrap();
        assert!(after_paper.wears(preset("paper")));
        assert_eq!(kept.get::<Value>(LOOK).unwrap().unwrap()["font"], json!("Alimama FangYuanTi VF"));
        assert!(kept.get::<Value>(LOOK).unwrap().unwrap().get("face").is_none());

        let obsidian = desk.edit_theme(after_paper.request(preset("obsidian")));
        let Ok(ThemeSave::Saved(undo_obsidian)) = obsidian.result else { panic!("save obsidian") };
        assert!(obsidian.latest.unwrap().wears(preset("obsidian")));
        assert_eq!(kept.get::<Value>(LOOK).unwrap(), Some(json!({"font": "Alimama FangYuanTi VF"})));
        assert_eq!(kept.get::<Value>(ISLAND).unwrap(), Some(json!({})));
        let look = desk.read_look().unwrap();
        assert_eq!(look.settings().font.as_deref(), Some("Alimama FangYuanTi VF"));
        assert_eq!(look.is_explicit("look/shade"), Ok(false));
        assert_eq!(look.is_explicit("look/base"), Ok(false));
        assert_eq!(look.is_explicit("look/accent"), Ok(false));

        assert!(matches!(undo_obsidian.undo().result, Ok(ThemeSave::Undone)));
        assert_eq!(kept.get::<Value>(LOOK).unwrap().unwrap()["font"], json!("Alimama FangYuanTi VF"));
        assert!(matches!(undo_paper.undo().result, Ok(ThemeSave::Undone)));
        assert_eq!(kept.get::<Value>(LOOK).unwrap(), Some(json!({"font": "Alimama FangYuanTi VF"})));
    }

    #[test]
    fn switching_to_a_default_face_theme_removes_face_instead_of_writing_explicit_defaults() {
        let (_home, kept, desk) = setup(json!({}));
        let initial = desk.read_theme().unwrap();
        let paper = desk.edit_theme(initial.request(preset("paper")));
        let Ok(ThemeSave::Saved(_)) = paper.result else { panic!("save paper") };
        let after_paper = paper.latest.unwrap();
        assert_eq!(desk.read_look().unwrap().settings().face, Face::Serif);

        let obsidian = desk.edit_theme(after_paper.request(preset("obsidian")));
        let Ok(ThemeSave::Saved(undo)) = obsidian.result else { panic!("save obsidian") };
        assert!(obsidian.latest.unwrap().wears(preset("obsidian")));
        let stored_look = kept.get::<Value>(LOOK).unwrap().unwrap();
        assert_eq!(stored_look, json!({}));
        let look = desk.read_look().unwrap();
        assert_eq!(look.settings().face, Face::Usual);
        assert_eq!(look.is_explicit("look/font"), Ok(false));

        assert!(matches!(undo.undo().result, Ok(ThemeSave::Undone)));
        assert_eq!(desk.read_look().unwrap().settings().face, Face::Serif);
    }
}

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use serde_json::{json, Value};

use super::json_config::{read_value, JsonConfig};
use super::uninstall::remove_file_if_exists;
use super::write_private_text_file;

pub struct StatuslineOrigin {
    pub settings_name: &'static str,
    pub next_file: &'static str,
    pub installed_file: &'static str,
    pub parked_file: &'static str,
    pub is_ours: fn(&str) -> bool,
}

pub fn same_file(left: &Path, right: &Path) -> bool {
    let same = |left: &Path, right: &Path| left == right || wsl_place(left).is_some_and(|place| wsl_place(right) == Some(place));
    same(left, right) || fs::canonicalize(left).is_ok_and(|left| fs::canonicalize(right).is_ok_and(|right| same(&left, &right)))
}

fn wsl_place(path: &Path) -> Option<(String, String)> {
    let text = path.to_string_lossy().replace('/', r"\");
    let share = text.strip_prefix(r"\\?\UNC\").or_else(|| text.strip_prefix(r"\\"))?;
    let (server, rest) = share.split_once('\\')?;
    if !["wsl$", "wsl.localhost"].iter().any(|name| server.eq_ignore_ascii_case(name)) {
        return None;
    }
    let (distro, inside) = rest.split_once('\\').unwrap_or((rest, ""));
    Some((distro.to_lowercase(), inside.trim_end_matches('\\').to_string()))
}

type Parked = BTreeMap<String, Option<String>>;

#[derive(PartialEq, Eq)]
enum Outcome {
    Restored,
    NotOurs,
    Unreachable,
}

const UNPLACED: &str = "";

fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Failed to read {}: {error}", path.display())),
    }
}

fn is_away(settings: &Path) -> bool {
    settings.parent().is_some_and(|dir| !dir.is_dir())
}

fn away_error(settings: &Path) -> String {
    format!("{} cannot be reached. Its original status line command is kept and goes back when this folder is used again", settings.display())
}

fn key_of(settings: &Path) -> String {
    settings.to_string_lossy().into_owned()
}

fn entry_for(parked: &Parked, settings: &Path) -> Option<String> {
    parked.keys().find(|key| *key != UNPLACED && same_file(Path::new(key), settings)).cloned()
}

impl StatuslineOrigin {
    fn recorded(&self, app_dir: &Path) -> Result<Option<PathBuf>, String> {
        let text = read_optional(&app_dir.join(self.installed_file))?;
        Ok(text.map(|text| PathBuf::from(text.trim())).filter(|path| path.is_absolute()))
    }

    fn next(&self, app_dir: &Path) -> Result<Option<String>, String> {
        let text = read_optional(&app_dir.join(self.next_file))?;
        Ok(text.map(|text| text.trim().to_string()).filter(|text| !text.is_empty()))
    }

    fn parked(&self, app_dir: &Path) -> Result<Parked, String> {
        let path = app_dir.join(self.parked_file);
        match read_optional(&path)? {
            Some(text) => serde_json::from_str(&text).map_err(|error| format!("Failed to read {}: {error}", path.display())),
            None => Ok(Parked::new()),
        }
    }

    fn save_parked(&self, app_dir: &Path, parked: &Parked) -> Result<(), String> {
        let path = app_dir.join(self.parked_file);
        if parked.is_empty() {
            return remove_file_if_exists(&path);
        }
        let text = serde_json::to_string_pretty(parked).map_err(|error| format!("Failed to serialize {}: {error}", path.display()))?;
        write_private_text_file(&path, &text)
    }

    fn wraps(&self, settings: &Path) -> bool {
        read_value(settings).is_some_and(|config| config["statusLine"]["command"].as_str().is_some_and(self.is_ours))
    }

    pub fn adopt(&self, app_dir: &Path, candidates: [&Path; 2]) -> Result<(), String> {
        let marker = app_dir.join(self.installed_file);
        if !marker.exists() || self.recorded(app_dir)?.is_some() {
            return Ok(());
        }
        if is_away(candidates[0]) {
            let next = self.next(app_dir)?;
            let mut parked = self.parked(app_dir)?;
            if entry_for(&parked, candidates[0]).is_none() {
                parked.insert(key_of(candidates[0]), next);
                self.save_parked(app_dir, &parked)?;
            }
        }
        match candidates.into_iter().find(|settings| self.wraps(settings)) {
            Some(settings) => write_private_text_file(&marker, &key_of(settings)),
            None => Ok(()),
        }
    }

    pub fn keep_for(&self, settings: &Path, app_dir: &Path) -> Result<(), String> {
        let recorded = self.recorded(app_dir)?;
        if !app_dir.join(self.installed_file).exists() || recorded.is_some_and(|path| same_file(&path, settings)) || !self.wraps(settings) {
            return Ok(());
        }
        let mut parked = self.parked(app_dir)?;
        if entry_for(&parked, settings).is_some() {
            return Ok(());
        }
        parked.insert(key_of(settings), self.next(app_dir)?);
        self.save_parked(app_dir, &parked)
    }

    pub fn out_of_place(&self, settings: &Path, app_dir: &Path) -> bool {
        self.recorded(app_dir).is_ok_and(|path| path.is_some_and(|path| !same_file(&path, settings)))
            || self.parked(app_dir).is_ok_and(|parked| entry_for(&parked, settings).is_some())
    }

    fn restore(&self, settings: &Path, next: Option<&str>) -> Result<Outcome, String> {
        if is_away(settings) {
            return Ok(Outcome::Unreachable);
        }
        let Some(mut config) = JsonConfig::open_filled(settings, self.settings_name)? else {
            return Ok(Outcome::NotOurs);
        };
        let Some(root) = config.value.as_object_mut() else {
            return Ok(Outcome::NotOurs);
        };
        if !root.get("statusLine").and_then(|line| line["command"].as_str()).is_some_and(self.is_ours) {
            return Ok(Outcome::NotOurs);
        }
        match (next, root.get_mut("statusLine")) {
            (Some(next), Some(Value::Object(line))) => {
                line.insert("command".into(), json!(next));
            }
            _ => {
                root.remove("statusLine");
            }
        }
        config.save_or_remove(&json!({}), settings.parent().unwrap_or(settings))?;
        Ok(Outcome::Restored)
    }

    fn leave(&self, previous: &Path, next: &Option<String>, parked: &mut Parked) -> Result<(), String> {
        let kept = entry_for(parked, previous).and_then(|key| parked.remove(&key));
        let original = kept.unwrap_or_else(|| next.clone());
        let left = match self.restore(previous, original.as_deref()) {
            Ok(Outcome::Restored | Outcome::NotOurs) => return Ok(()),
            Ok(Outcome::Unreachable) => Err(away_error(previous)),
            Err(error) => Err(format!("{}: {error}", previous.display())),
        };
        parked.insert(key_of(previous), original);
        left
    }

    pub fn take_over(&self, settings: &Path, app_dir: &Path, command: Option<&str>) -> Result<(), String> {
        let marker = app_dir.join(self.installed_file);
        let next = self.next(app_dir)?;
        let recorded = self.recorded(app_dir)?;
        let mut parked = self.parked(app_dir)?;
        let ours = command.is_some_and(self.is_ours);
        let here = recorded.as_deref().is_some_and(|path| same_file(path, settings));
        match recorded.filter(|_| !here) {
            Some(previous) => {
                let _ = self.leave(&previous, &next, &mut parked);
            }
            None if !here && !ours && marker.exists() => {
                parked.entry(UNPLACED.to_string()).or_insert_with(|| next.clone());
            }
            None => {}
        }
        self.save_parked(app_dir, &parked)?;
        let entry = entry_for(&parked, settings).or_else(|| (ours && !here).then(|| UNPLACED.to_string()));
        let kept = entry.and_then(|key| parked.remove(&key));
        let original = if ours { kept.unwrap_or(next) } else { command.map(str::to_string) };
        match original {
            Some(original) => write_private_text_file(&app_dir.join(self.next_file), &original)?,
            None => remove_file_if_exists(&app_dir.join(self.next_file))?,
        }
        write_private_text_file(&marker, &key_of(settings))?;
        self.save_parked(app_dir, &parked)
    }

    pub fn uninstall(&self, settings: &Path, app_dir: &Path) -> Result<(), String> {
        let marker = app_dir.join(self.installed_file);
        let next = self.next(app_dir)?;
        let recorded = self.recorded(app_dir)?;
        let mut parked = self.parked(app_dir)?;
        let unplaced = marker.exists() && recorded.is_none();
        let here = recorded.as_deref().is_some_and(|path| same_file(path, settings));
        let left = match recorded.filter(|_| !here) {
            Some(previous) => self.leave(&previous, &next, &mut parked),
            None => Ok(()),
        };
        self.save_parked(app_dir, &parked)?;
        let entry = entry_for(&parked, settings).or_else(|| (!here && self.wraps(settings)).then(|| UNPLACED.to_string()));
        let kept = entry.and_then(|key| parked.remove(&key));
        let known = here || kept.is_some();
        let already_said = kept.is_some() && !marker.exists();
        let original = kept.unwrap_or_else(|| next.clone());
        let outcome = self.restore(settings, original.as_deref())?;
        let away = known && outcome == Outcome::Unreachable;
        if away {
            parked.insert(key_of(settings), original);
        }
        self.save_parked(app_dir, &parked)?;
        let left = if away && !already_said { left.and(Err(away_error(settings))) } else { left };
        if unplaced && outcome != Outcome::Restored && next.is_some() {
            return left;
        }
        remove_file_if_exists(&app_dir.join(self.next_file))?;
        remove_file_if_exists(&marker)?;
        left
    }
}

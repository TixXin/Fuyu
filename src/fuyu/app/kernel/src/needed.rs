use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::Arc,
};

use fuyu_api::Manifest;
use serde_json::Value;

use crate::{
    kernel::Kernel, lock, package::Package, shared::Shared, unit::Status,
};

const KEY: &str = "start_if";
const SETTING: &str = "setting:";

fn asked(manifest: &Manifest) -> Option<Vec<&str>> {
    match manifest.extra.get(KEY) {
        None => Some(Vec::new()),
        Some(Value::String(one)) => Some(vec![one]),
        Some(Value::Array(many)) => many.iter().map(Value::as_str).collect(),
        Some(_) => None,
    }
}

fn configs(home: Option<PathBuf>, env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if cfg!(windows) {
        env("APPDATA").map(PathBuf::from)
    } else {
        home.map(|home| home.join("Library").join("Application Support"))
    }
}

fn placed(
    entry: &str,
    home: Option<PathBuf>,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    let (base, rest) = if let Some(rest) = entry.strip_prefix("~/") {
        (home?, rest)
    } else if let Some(rest) = entry.strip_prefix("{config}/") {
        (configs(home, env)?, rest)
    } else if let Some(named) = entry.strip_prefix('$') {
        let (name, rest) = named.split_once('/').unwrap_or((named, ""));
        (PathBuf::from(env(name)?), rest)
    } else {
        (PathBuf::new(), entry)
    };
    let found = if rest.is_empty() { base } else { base.join(rest) };
    found.is_absolute().then_some(found)
}

fn climbs(entry: &str) -> bool {
    entry.split(['/', '\\']).any(|part| part == "..")
}

fn is_drive_place(entry: &str) -> bool {
    matches!(
        entry.as_bytes(),
        [drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic()
    )
}

fn is_place(entry: &str) -> bool {
    let named = entry.strip_prefix('$').is_none_or(|named| {
        let name = named.split('/').next().unwrap_or_default();
        !name.is_empty() && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
    });
    let rooted = ["~/", "{config}/", "$"].iter().any(|start| entry.starts_with(start));
    named
        && !climbs(entry)
        && (rooted || Path::new(entry).is_absolute() || entry.starts_with('/') || is_drive_place(entry))
}

pub fn problems(manifest: &Manifest) -> Vec<String> {
    let Some(asked) = asked(manifest) else {
        return vec![format!("{KEY} has to be a folder or a list of folders")];
    };
    let is_fine = |entry: &&str| match entry.strip_prefix(SETTING) {
        Some(key) => manifest.settings.iter().any(|setting| setting.key == key),
        None => is_place(entry),
    };
    let odd = asked.into_iter().filter(|entry| !is_fine(entry));
    odd.map(|entry| format!("{KEY} has an entry that is not a place: {entry:?}"))
        .collect()
}

impl Package {
    fn wanted_here(&self, chosen: impl Fn(&str) -> bool) -> bool {
        let asked = asked(&self.manifest).unwrap_or_default();
        let env = |name: &str| std::env::var_os(name);
        let there = |entry: &&str| match entry.strip_prefix(SETTING) {
            Some(key) => chosen(key),
            None => placed(entry, std::env::home_dir(), &env).is_some_and(|place| place.exists()),
        };
        asked.is_empty() || asked.iter().any(there)
    }
}

impl Shared {
    pub fn is_needed(&self, package: &Package) -> bool {
        if !lock(&self.book).has_head(&package.manifest) {
            return false;
        }
        package.wanted_here(|key| match self.settings_of(&package.id) {
            Ok(set) => set.get(key).and_then(Value::as_str).is_some_and(|chosen| !chosen.trim().is_empty()),
            Err(_) => true,
        })
    }

    fn not_needed(&self) -> Vec<Arc<str>> {
        let book = lock(&self.book);
        let unneeded = book.units.iter().filter(|(id, unit)| {
            book.roster.on(id) && matches!(*lock(&unit.status), Status::NotNeeded)
        });
        unneeded.map(|(id, _)| Arc::clone(id)).collect()
    }

    async fn look_for_needed(&self) {
        for id in self.not_needed() {
            let Some(unit) = self.unit(&id) else { return };
            let _one_at_a_time = unit.gate.lock_owned().await;
            if !self.same_unit(&id, &unit) {
                continue;
            }
            let package = lock(&self.book).packages.get(&id).cloned();
            if self.not_needed().contains(&id) && package.is_some_and(|package| self.is_needed(&package)) {
                self.wake(&id);
            }
        }
    }
}

impl Kernel {
    /// Starts what was left alone because its program was not here, when it is here now.
    pub fn look_for_needed(&self) {
        let shared = Arc::clone(&self.0);
        self.0.runtime.spawn(async move { shared.look_for_needed().await });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(more: &str) -> Vec<String> {
        let text = format!(
            "id = \"@a/b\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\nicon = \"i\"\n{more}\n\
             settings = [{{ key = \"configDir\", kind = \"folder\", title = {{ zh = \"a\", en = \"a\" }}, default = \"\" }}]\n\
             [title]\nzh = \"a\"\nen = \"a\"\n[summary]\nzh = \"a\"\nen = \"a\"\n"
        );
        problems(&toml::from_str(&text).unwrap())
    }

    #[test]
    fn a_place_is_a_folder_a_moved_folder_or_a_setting_of_the_plugin() {
        assert!(found("").is_empty());
        assert!(found("start_if = \"~/.tea\"").is_empty());
        assert!(found("start_if = [\"~/.tea\", \"{config}/tea\", \"$TEA_HOME\", \"$TEA_HOME/in\", \"setting:configDir\"]").is_empty());
        for odd in ["7", "[7]", "\"\"", "\"tea\"", "\"~/../tea\"", "\"$\"", "\"$TEA HOME\"", "\"setting:other\""] {
            assert_eq!(found(&format!("start_if = {odd}")).len(), 1, "{odd}");
        }
    }

    #[test]
    fn what_our_own_plugins_ask_for_is_understood() {
        let plugins = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
        let mut asking = 0;
        for entry in std::fs::read_dir(plugins).unwrap().flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path().join("Cargo.toml")) else { continue };
            let mut whole: Value = toml::from_str(&text).unwrap();
            let about = &mut whole["package"]["metadata"]["fuyu"];
            if about.get(KEY).is_none() {
                continue;
            }
            about["version"] = "1.0.0".into();
            about["license"] = "MIT".into();
            let manifest: Manifest = serde_json::from_value(about.take()).unwrap();
            assert!(problems(&manifest).is_empty(), "{}: {:?}", manifest.id, problems(&manifest));
            asking += 1;
        }
        assert_ne!(asking, 0);
    }

    #[test]
    fn a_moved_folder_counts_only_when_the_whole_path_is_given() {
        let base = std::env::temp_dir();
        let env = |name: &str| match name {
            "WHOLE" => Some(base.clone().into_os_string()),
            "PART" => Some("tea".into()),
            _ => None,
        };
        let place = |entry: &str| placed(entry, Some(base.join("home")), &env);
        assert_eq!(place("$WHOLE"), Some(base.clone()));
        assert_eq!(place("$WHOLE/in"), Some(base.join("in")));
        assert_eq!(place("~/.tea"), Some(base.join("home").join(".tea")));
        assert_eq!(place("$PART"), None);
        assert_eq!(place("$NOT_SET/in"), None);
    }

    #[test]
    fn windows_drive_and_unix_paths_in_start_if_are_accepted_on_every_host() {
        let valid = r#"start_if = ["C:/Program Files/App", "D:\\Tools\\App", "/Applications/App.app"]"#;
        assert!(found(valid).is_empty());
        for odd in ["\"C:App\"", "\"1:/App\"", "\"C:/App/../Other\""] {
            assert_eq!(found(&format!("start_if = {odd}")).len(), 1, "{odd}");
        }
    }
}

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use crate::place::{inside, resolved};

pub const USER_HOME: &str = "FUYU_USER_HOME";
const TEST_DATA: &str = "FUYU_NEXT_HOME";
const OWN_HOME: &str = if cfg!(windows) { "USERPROFILE" } else { "HOME" };

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Confine {
    home: Option<PathBuf>,
    on: bool,
}

impl Confine {
    pub fn here() -> Self {
        Self::read(|name| std::env::var_os(name), cfg!(debug_assertions))
    }

    pub fn read(var: impl Fn(&str) -> Option<OsString>, debug: bool) -> Self {
        let set = |name| var(name).filter(|value| !value.is_empty()).map(PathBuf::from);
        let given = set(USER_HOME);
        let own = given.is_some() && given == set(OWN_HOME) && set(TEST_DATA).is_none();
        Self {
            on: !own && (debug || given.is_some() || set(TEST_DATA).is_some()),
            home: given.filter(|home| home.is_absolute()),
        }
    }

    pub fn home(&self) -> Option<&Path> {
        self.home.as_deref()
    }

    pub fn lets(&self, path: &Path) -> bool {
        !self.on
            || self
                .home
                .as_deref()
                .is_some_and(|home| inside(&resolved(home), path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(set: &[(&str, &str)], debug: bool) -> Confine {
        Confine::read(
            |name| {
                let found = set.iter().find(|(key, _)| *key == name);
                found.map(|(_, value)| OsString::from(value))
            },
            debug,
        )
    }

    #[test]
    fn an_app_somebody_opened_writes_where_they_ask() {
        let open = read(&[], false);
        assert!(open.lets(Path::new("/anywhere/settings.json")));
        assert_eq!(open.home(), None);
    }

    #[test]
    fn a_debug_build_somebody_opened_for_themselves_writes_where_they_ask() {
        let own = std::env::temp_dir().join("fuyu-confine-own");
        let own = own.to_string_lossy().into_owned();
        let elsewhere = Path::new("/elsewhere/settings.json");
        assert!(read(&[(USER_HOME, &own), (OWN_HOME, &own)], true).lets(elsewhere));
        assert!(!read(&[(OWN_HOME, &own)], true).lets(elsewhere));
        assert!(!read(&[(USER_HOME, &own), (OWN_HOME, "/someone/else")], true).lets(elsewhere));
        assert!(!read(&[(USER_HOME, &own), (OWN_HOME, &own), (TEST_DATA, &own)], true).lets(elsewhere));
        assert!(!read(&[(USER_HOME, ""), (OWN_HOME, "")], true).lets(elsewhere));
    }

    #[test]
    fn a_test_run_writes_only_under_the_home_it_was_given() {
        let home = std::env::temp_dir().join("fuyu-confine-home");
        let given = home.to_string_lossy().into_owned();
        let inside_it = resolved(&home).join(".claude").join("settings.json");
        for debug in [true, false] {
            let kept = read(&[(USER_HOME, &given)], debug);
            assert!(kept.lets(&inside_it));
            assert!(!kept.lets(Path::new("/elsewhere/settings.json")));
            assert_eq!(kept.home(), Some(home.as_path()));
        }
        assert!(!read(&[], true).lets(&inside_it));
        assert!(!read(&[(TEST_DATA, &given)], false).lets(&inside_it));
        assert!(!read(&[(USER_HOME, "not/a/full/path")], false).lets(&inside_it));
    }
}

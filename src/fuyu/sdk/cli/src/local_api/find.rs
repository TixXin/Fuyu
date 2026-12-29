use std::ffi::OsString;
use std::iter::{once, once_with};
use std::path::{Path, PathBuf};

use fuyu_relay::home_of_program;
use serde::Deserialize;

const FILE: &str = "local-api.json";
const POINTER: &str = "home-next.json";
const PORTABLE: &str = "fuyu-portable.txt";
const BESIDE: &str = "data";
const BEFORE: &str = ".fuyu";
const DEVELOPING: &str = "com.tixxin.fuyu-next.dev";
const RELEASED: Option<&str> = option_env!("FUYU_RELEASE_NAME");
const NAME: &str = match RELEASED {
    Some(name) => name,
    None => DEVELOPING,
};
const HOME: &str = "FUYU_NEXT_HOME";
const HOME_BEFORE: &str = "FUYU_HOME";
const PROFILE: &str = if cfg!(windows) { "USERPROFILE" } else { "HOME" };

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalApi {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub allow_write: bool,
    #[serde(default)]
    pub allow_notify: bool,
    pub port: u16,
    pub token: String,
}

struct Search<'a> {
    name: &'a str,
    released: bool,
    read: &'a dyn Fn(&str) -> Option<OsString>,
    program: Option<&'a Path>,
}

fn portable(program: &Path) -> Option<PathBuf> {
    let folder = program.parent()?;
    let marked = [Some(folder), folder.parent()].into_iter().flatten().find(|folder| folder.join(PORTABLE).is_file());
    marked.map(|folder| folder.join(BESIDE))
}

fn pointed(app_data: &Path) -> Option<PathBuf> {
    #[derive(Deserialize)]
    struct Pointer {
        home: String,
    }
    let text = match std::fs::read_to_string(app_data.join(POINTER)) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => std::fs::read_to_string(app_data.join("home.json")).ok()?,
        Err(_) => return None,
    };
    let pointer: Pointer = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    absolute(pointer.home.trim())
}

fn absolute(path: impl Into<PathBuf>) -> Option<PathBuf> {
    Some(path.into()).filter(|path| path.is_absolute())
}

impl Search<'_> {
    fn folder(&self, name: &str) -> Option<PathBuf> {
        absolute((self.read)(name)?)
    }

    fn named(&self, name: &str) -> Option<PathBuf> {
        absolute((self.read)(name)?.to_str()?.trim())
    }

    fn app_data(&self) -> Option<PathBuf> {
        let folder = if cfg!(windows) {
            self.folder("APPDATA")
        } else if cfg!(target_os = "macos") {
            self.folder("HOME").map(|home| home.join("Library").join("Application Support"))
        } else {
            self.folder("XDG_CONFIG_HOME").or_else(|| self.folder("HOME").map(|home| home.join(".config")))
        };
        folder.map(|folder| folder.join(self.name))
    }

    fn find(&self) -> PathBuf {
        if let Some(home) = self.named(HOME) {
            return home.join(FILE);
        }
        let app_data = self.app_data();
        let usual = [self.program.and_then(portable), app_data.clone()];
        let copied = self.program.and_then(home_of_program);
        let moved = once_with(|| app_data.as_deref().and_then(pointed));
        let before = [self.named(HOME_BEFORE), self.folder(PROFILE).map(|profile| profile.join(BEFORE))];
        let homes = once(copied).chain(usual.clone()).chain(moved).chain(before.into_iter().filter(|_| self.released)).flatten();
        let there = homes.map(|home| home.join(FILE)).find(|file| file.is_file());
        there.unwrap_or_else(|| usual.into_iter().flatten().next().unwrap_or_default().join(FILE))
    }
}

pub fn find() -> PathBuf {
    let program = std::env::current_exe().ok();
    Search { name: NAME, released: RELEASED == Some("com.tixxin.fuyu"), read: &|name| std::env::var_os(name), program: program.as_deref() }.find()
}

fn parse(text: &str) -> Result<LocalApi, String> {
    let settings: LocalApi = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| format!("it is not valid: {error}"))?;
    if settings.port == 0 || settings.token.trim().is_empty() {
        return Err("it has no port or access token yet".to_owned());
    }
    Ok(settings)
}

pub fn load(file: &Path) -> Result<LocalApi, String> {
    let text = std::fs::read_to_string(file).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            format!("Fuyu's local API settings were not found at {}. Open Fuyu, go to Settings > Local API and switch it on.", file.display())
        } else {
            format!("Could not read {}: {error}", file.display())
        }
    })?;
    parse(&text).map_err(|reason| format!("{} could not be used ({reason}). Open Fuyu, go to Settings > Local API and switch it on.", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE: Option<&str> = Some("com.tixxin.fuyu");

    struct Computer(PathBuf);

    impl Computer {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("fuyu-local-api-{name}-{}", std::process::id()));
            drop(std::fs::remove_dir_all(&root));
            std::fs::create_dir_all(&root).unwrap();
            Self(root)
        }

        fn app_data(&self, name: &str) -> PathBuf {
            let mut folder = self.0.clone();
            let above: &[&str] = if cfg!(windows) { &["Roaming"] } else if cfg!(target_os = "macos") { &["Library", "Application Support"] } else { &[".config"] };
            folder.extend(above);
            folder.join(name)
        }

        fn write(&self, folder: &Path, name: &str, text: &str) -> PathBuf {
            std::fs::create_dir_all(folder).unwrap();
            let file = folder.join(name);
            std::fs::write(&file, text).unwrap();
            file
        }

        fn find(&self, released: Option<&str>, program: Option<&Path>, more: &[(&str, &Path)]) -> PathBuf {
            let read = |name: &str| {
                let own = match name {
                    "HOME" | "USERPROFILE" => Some(self.0.clone()),
                    "APPDATA" => Some(self.0.join("Roaming")),
                    _ => None,
                };
                more.iter().find(|(given, _)| *given == name).map(|(_, value)| value.to_path_buf()).or(own).map(PathBuf::into_os_string)
            };
            Search { name: released.unwrap_or(DEVELOPING), released: released.is_some(), read: &read, program }.find()
        }
    }

    impl Drop for Computer {
        fn drop(&mut self) {
            drop(std::fs::remove_dir_all(&self.0));
        }
    }

    #[test]
    fn a_home_named_for_the_new_version_wins_whether_the_file_is_there_or_not() {
        let computer = Computer::new("named");
        computer.write(&computer.app_data("com.tixxin.fuyu"), FILE, "{}");
        let (one, two) = (computer.0.join("one"), computer.0.join("two"));
        for released in [RELEASE, None] {
            assert_eq!(computer.find(released, None, &[("FUYU_HOME", &one), ("FUYU_NEXT_HOME", &two)]), two.join(FILE));
        }
        for relative in ["relative", " "] {
            assert_eq!(computer.find(RELEASE, None, &[("FUYU_NEXT_HOME", Path::new(relative))]), computer.app_data("com.tixxin.fuyu").join(FILE));
        }
    }

    #[test]
    fn it_is_the_first_place_that_has_the_file() {
        let computer = Computer::new("first");
        let (stick, app_data) = (computer.0.join("stick"), computer.app_data("com.tixxin.fuyu"));
        let (moved, asked) = (computer.0.join("moved"), computer.0.join("asked"));
        let (carried, program) = (stick.join("data"), stick.join("fuyu"));
        let find = || computer.find(RELEASE, Some(&program), &[("FUYU_HOME", &asked)]);
        assert_eq!(find(), app_data.join("local-api.json"));
        computer.write(&stick, PORTABLE, "");
        computer.write(&app_data, POINTER, &format!("\u{feff}{}", serde_json::json!({ "home": moved, "since": 1 })));
        let old = computer.write(&computer.0.join("legacy"), FILE, "{}");
        computer.write(&app_data, "home.json", &serde_json::json!({ "home": old.parent().unwrap() }).to_string());
        let places = [&carried, &app_data, &moved, &asked, &computer.0.join(".fuyu")];
        let files = places.map(|folder| computer.write(folder, "local-api.json", "{}"));
        for file in &files {
            assert_eq!(&find(), file);
            std::fs::remove_file(file).unwrap();
        }
        assert_eq!(find(), files[0], "an old pointer cannot override the new one");
        std::fs::remove_file(app_data.join(POINTER)).unwrap();
        assert_eq!(find(), old);
    }

    #[test]
    fn a_pointer_or_a_name_that_leads_nowhere_is_passed_over() {
        let computer = Computer::new("nowhere");
        let before = computer.write(&computer.0.join(".fuyu"), FILE, "{}");
        for broken in ["{", r#"{"home":"relative"}"#] {
            computer.write(&computer.app_data("com.tixxin.fuyu"), POINTER, broken);
            assert_eq!(computer.find(RELEASE, None, &[("FUYU_HOME", Path::new("relative"))]), before);
        }
    }

    #[test]
    fn a_portable_copy_keeps_to_the_folder_beside_it() {
        let computer = Computer::new("portable");
        computer.write(&computer.app_data("com.tixxin.fuyu"), FILE, "{}");
        let folder = computer.0.join("stick");
        computer.write(&folder, PORTABLE, "");
        let file = computer.write(&folder.join(BESIDE), FILE, "{}");
        for program in [folder.join("fuyu"), folder.join("bin").join("fuyu")] {
            assert_eq!(computer.find(RELEASE, Some(&program), &[]), file);
        }
    }

    #[test]
    fn the_copy_the_hooks_run_keeps_to_the_home_it_lies_in() {
        let computer = Computer::new("copied");
        let usual = computer.write(&computer.app_data("com.tixxin.fuyu"), FILE, "{}");
        let home = computer.0.join("home");
        let program = home.join("bin").join("fuyu");
        assert_eq!(computer.find(RELEASE, Some(&program), &[]), usual);
        let own = computer.write(&home, FILE, "{}");
        assert_eq!(computer.find(RELEASE, Some(&program), &[]), own);
    }

    #[test]
    fn a_development_build_never_reaches_the_installed_one() {
        let computer = Computer::new("developing");
        computer.write(&computer.app_data("com.tixxin.fuyu"), FILE, "{}");
        computer.write(&computer.0.join(BEFORE), FILE, "{}");
        let named = computer.0.join("named");
        assert_eq!(computer.find(None, None, &[(HOME_BEFORE, &named)]), computer.app_data(DEVELOPING).join(FILE));
    }

    #[test]
    fn the_names_are_the_ones_the_program_goes_by() {
        let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app");
        let places = std::fs::read_to_string(app.join("fuyu/src/places.rs")).unwrap();
        for name in [DEVELOPING, HOME, PORTABLE, "FUYU_RELEASE_NAME"] {
            assert!(places.contains(&format!("\"{name}\"")), "{name}");
        }
        let home = std::fs::read_to_string(app.join("kernel/src/home.rs")).unwrap();
        for (name, value) in [("POINTER", POINTER), ("PORTABLE", PORTABLE), ("BESIDE", BESIDE)] {
            assert!(home.contains(&format!("const {name}: &str = \"{value}\";")), "{name}");
        }
    }

    #[test]
    fn the_file_is_read_with_its_mark_and_refused_without_a_port_or_a_token() {
        let read = parse("\u{feff}{ \"enabled\": true, \"allowWrite\": true, \"port\": 39271, \"token\": \"abc\" }").unwrap();
        assert_eq!(read, LocalApi { enabled: true, allow_write: true, allow_notify: false, port: 39271, token: "abc".into() });
        assert!(!parse(r#"{ "port": 39271, "token": "abc" }"#).unwrap().enabled);
        for broken in [r#"{ "port": 39271, "token": " " }"#, r#"{ "port": 0, "token": "abc" }"#, r#"{ "token": "abc" }"#, "not json"] {
            assert!(parse(broken).is_err(), "{broken}");
        }
    }
}

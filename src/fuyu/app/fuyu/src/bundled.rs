use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use app_kernel::{Kernel, Package, Patience};
use app_migrate::switches::Switches;

const FOLDER: &str = "bundled";
const MAC: bool = cfg!(target_os = "macos");
pub const RECORD: &str = "bundled.json";

#[derive(Debug, PartialEq, Eq)]
pub struct Shipped {
    pub command: PathBuf,
    pub plugins: PathBuf,
    pub frameworks: Option<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Install,
    Remember,
    Leave,
}

fn step(put: Option<&str>, now: Option<&str>, ours: &str) -> Step {
    match (put, now) {
        (None, None) => Step::Install,
        (None, Some(now)) if now == ours => Step::Remember,
        (Some(put), Some(now)) if put == now && now != ours => Step::Install,
        _ => Step::Leave,
    }
}

pub trait Before {
    fn wanted(&self, plugin: &str) -> Option<bool>;
    fn settings(&self, plugin: &str) -> Vec<(&'static str, bool)>;
}

impl Before for Switches {
    fn wanted(&self, plugin: &str) -> Option<bool> {
        Switches::wanted(self, plugin)
    }

    fn settings(&self, plugin: &str) -> Vec<(&'static str, bool)> {
        Switches::settings(self, plugin).collect()
    }
}

fn starts_on(old: Option<&impl Before>, plugin: &str, off_at_first: bool) -> bool {
    old.and_then(|old| old.wanted(plugin)).unwrap_or(!off_at_first)
}

fn places(program: &Path, mac: bool) -> Option<Shipped> {
    let folder = program.parent()?;
    let above = folder.parent().filter(|_| mac);
    let frameworks = above.map(|above| above.join("Frameworks"));
    if let Some(contents) = above.filter(|_| folder.ends_with("Contents/MacOS")) {
        return Some(Shipped { command: folder.join("fuyu-cli"), plugins: contents.join("Resources").join(FOLDER), frameworks });
    }
    let command = if mac { "fuyu" } else { "fuyu.exe" };
    Some(Shipped { command: folder.join("bin").join(command), plugins: folder.join(FOLDER), frameworks })
}

pub fn shipped(program: &Path) -> Option<Shipped> {
    places(program, MAC)
}

fn shipped_with_this_program() -> Option<Shipped> {
    shipped(&std::env::current_exe().ok()?)
}

pub fn plugins() -> Option<PathBuf> {
    shipped_with_this_program().map(|shipped| shipped.plugins).filter(|folder| folder.is_dir())
}

pub fn frameworks() -> Option<PathBuf> {
    shipped_with_this_program()?.frameworks.filter(|folder| folder.is_dir())
}

fn keep(record: &Path, put: &BTreeMap<String, String>) {
    let fresh = record.with_extension("tmp");
    let written = serde_json::to_vec(put)
        .map_err(std::io::Error::other)
        .and_then(|bytes| fs::write(&fresh, bytes))
        .and_then(|()| fs::rename(&fresh, record));
    if let Err(error) = written {
        log::warn!("which bundled plugins are in could not be written down: {error}");
    }
}

pub async fn install(kernel: &Kernel, folder: &Path, record: &Path, old: Option<&(impl Before + Sync)>) {
    let Ok(found) = fs::read_dir(folder) else { return log::error!("the bundled plugins could not be listed") };
    let mut put: BTreeMap<String, String> =
        fs::read(record).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    for package in found.flatten().map(|entry| entry.path()) {
        let read = match Package::read(&package) {
            Ok(read) => read,
            Err(error) => {
                log::warn!("{} is not a plugin: {error}", package.display());
                continue;
            }
        };
        let (id, ours, off_at_first) = (read.id, read.manifest.version.clone(), read.manifest.off_at_first());
        let now = kernel.plugins().into_iter().find(|plugin| plugin.id == id).map(|plugin| plugin.version);
        match step(put.get(&*id).map(String::as_str), now.as_deref(), &ours) {
            Step::Leave => continue,
            Step::Install => {
                let first = now.is_none();
                let done = if first && !starts_on(old, &id, off_at_first) {
                    kernel.install_off(package, true, Patience::Background).await
                } else {
                    kernel.install(package, true, Patience::Background).await
                };
                if let Err(error) = done {
                    log::warn!("{id} was not installed: {error}");
                    continue;
                }
                log::info!("{id} {ours} is installed from the bundle");
                for (key, value) in old.filter(|_| first).into_iter().flat_map(|old| old.settings(&id)) {
                    if let Err(error) = kernel.adopt(&id, key, value.into()) {
                        log::warn!("{id}: {key} of the old version was not brought over: {error}");
                    }
                }
            }
            Step::Remember => {}
        }
        put.insert(id.to_string(), ours);
        keep(record, &put);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_windows_everything_is_beside_the_program() {
        for program in ["C:/Fuyu/fuyu.exe", "C:/Contents/MacOS/fuyu.exe"] {
            let folder = Path::new(program).parent().unwrap();
            let shipped = places(Path::new(program), false).unwrap();
            assert_eq!(shipped.command, folder.join("bin").join("fuyu.exe"));
            assert_eq!(shipped.plugins, folder.join("bundled"));
            assert_eq!(shipped.frameworks, None);
        }
    }

    #[test]
    fn in_an_app_on_a_mac_everything_is_where_the_bundle_keeps_it() {
        for (app, program) in [("/Applications/Fuyu.app", "fuyu"), ("/Users/me/我的 apps/Fuyu Next.app", "fuyu-next")] {
            let contents = Path::new(app).join("Contents");
            let shipped = places(&contents.join("MacOS").join(program), true).unwrap();
            assert_eq!(shipped.command, contents.join("MacOS").join("fuyu-cli"));
            assert_eq!(shipped.plugins, contents.join("Resources").join("bundled"));
            assert_eq!(shipped.frameworks, Some(contents.join("Frameworks")));
        }
    }

    #[test]
    fn a_program_on_a_mac_that_is_in_no_app_has_its_files_beside_it_and_the_frameworks_above() {
        for folder in ["/work/target/debug", "/work/MacOS", "/work/Contents"] {
            let shipped = places(&Path::new(folder).join("fuyu"), true).unwrap();
            assert_eq!(shipped.command, Path::new(folder).join("bin").join("fuyu"));
            assert_eq!(shipped.plugins, Path::new(folder).join("bundled"));
            assert_eq!(shipped.frameworks, Some(Path::new(folder).with_file_name("Frameworks")));
        }
    }

    #[test]
    fn a_plugin_new_to_this_computer_goes_in() {
        assert_eq!(step(None, None, "1.0.0"), Step::Install);
        assert_eq!(step(None, Some("1.0.0"), "1.0.0"), Step::Remember);
    }

    #[test]
    fn what_the_user_removed_stays_out() {
        assert_eq!(step(Some("1.0.0"), None, "1.0.0"), Step::Leave);
        assert_eq!(step(Some("1.0.0"), None, "1.1.0"), Step::Leave);
    }

    struct Had;

    impl Before for Had {
        fn wanted(&self, plugin: &str) -> Option<bool> {
            match plugin {
                "@fuyu/had" => Some(true),
                "@fuyu/had-not" => Some(false),
                _ => None,
            }
        }

        fn settings(&self, _: &str) -> Vec<(&'static str, bool)> {
            Vec::new()
        }
    }

    #[test]
    fn the_old_switch_beats_what_the_plugin_says_about_itself() {
        assert!(starts_on(None::<&Had>, "@fuyu/unknown", false));
        assert!(!starts_on(None::<&Had>, "@fuyu/unknown", true));
        assert!(starts_on(Some(&Had), "@fuyu/had", true));
        assert!(!starts_on(Some(&Had), "@fuyu/had-not", false));
        assert!(!starts_on(Some(&Had), "@fuyu/unknown", true));
    }

    #[test]
    fn only_a_copy_from_the_bundle_follows_the_bundle() {
        assert_eq!(step(Some("1.0.0"), Some("1.0.0"), "1.0.0"), Step::Leave);
        assert_eq!(step(Some("1.0.0"), Some("1.0.0"), "1.1.0"), Step::Install);
        assert_eq!(step(Some("1.0.0"), Some("2.0.0"), "1.1.0"), Step::Leave);
        assert_eq!(step(None, Some("2.0.0"), "1.1.0"), Step::Leave);
    }
}

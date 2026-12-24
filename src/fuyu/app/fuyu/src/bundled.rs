use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use app_kernel::{Kernel, Package, Patience};

const FOLDER: &str = "bundled";
pub const RECORD: &str = "bundled.json";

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

pub fn beside_the_program() -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.join(FOLDER);
    folder.is_dir().then_some(folder)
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

pub async fn install(kernel: &Kernel, folder: &Path, record: &Path) {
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
        let (id, ours) = (read.id, read.manifest.version.clone());
        let now = kernel.plugins().into_iter().find(|plugin| plugin.id == id).map(|plugin| plugin.version);
        match step(put.get(&*id).map(String::as_str), now.as_deref(), &ours) {
            Step::Leave => continue,
            Step::Install => {
                if let Err(error) = kernel.install(package, true, Patience::Background).await {
                    log::warn!("{id} was not installed: {error}");
                    continue;
                }
                log::info!("{id} {ours} is installed from the bundle");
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
    fn a_plugin_new_to_this_computer_goes_in() {
        assert_eq!(step(None, None, "1.0.0"), Step::Install);
        assert_eq!(step(None, Some("1.0.0"), "1.0.0"), Step::Remember);
    }

    #[test]
    fn what_the_user_removed_stays_out() {
        assert_eq!(step(Some("1.0.0"), None, "1.0.0"), Step::Leave);
        assert_eq!(step(Some("1.0.0"), None, "1.1.0"), Step::Leave);
    }

    #[test]
    fn only_a_copy_from_the_bundle_follows_the_bundle() {
        assert_eq!(step(Some("1.0.0"), Some("1.0.0"), "1.0.0"), Step::Leave);
        assert_eq!(step(Some("1.0.0"), Some("1.0.0"), "1.1.0"), Step::Install);
        assert_eq!(step(Some("1.0.0"), Some("2.0.0"), "1.1.0"), Step::Leave);
        assert_eq!(step(None, Some("2.0.0"), "1.1.0"), Step::Leave);
    }
}

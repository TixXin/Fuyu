use std::{
    io,
    path::{Path, PathBuf},
};

use semver::Version;
use serde::{Deserialize, Serialize};

use super::{
    manifest::{self, Offer},
    signed,
};
use crate::backup::files;

const PART: &str = "part";
const ABOUT: &str = "part.json";

pub trait Fetch {
    fn text(&self, url: &str) -> Result<String, String>;
    fn file(&self, url: &str, into: &Path, from: u64, most: u64) -> Result<(), String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Beta,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Endpoints {
    pub stable: Vec<String>,
    pub beta: Vec<String>,
    pub mirrors: Vec<String>,
}

#[derive(PartialEq, Eq, Serialize, Deserialize)]
struct About {
    url: String,
    signature: String,
}

fn ask(fetch: &dyn Fetch, urls: &[String], platforms: &[&str]) -> Result<Offer, String> {
    let mut newest: Option<Offer> = None;
    let mut trouble = "there is nowhere to ask".to_owned();
    for url in urls {
        match fetch.text(url).and_then(|document| manifest::offer(&document, platforms)) {
            Ok(offer) if newest.as_ref().is_none_or(|held| offer.version > held.version) => newest = Some(offer),
            Ok(_) => {}
            Err(error) => trouble = error,
        }
    }
    newest.ok_or(trouble)
}

pub fn check(
    fetch: &dyn Fetch,
    endpoints: &Endpoints,
    channel: Channel,
    current: &Version,
    platforms: &[&str],
) -> Result<Option<Offer>, String> {
    let beta = (channel == Channel::Beta).then(|| ask(fetch, &endpoints.beta, platforms));
    let offer = match beta {
        Some(Ok(offer)) => offer,
        _ => {
            let offer = ask(fetch, &endpoints.stable, platforms)?;
            if channel == Channel::Stable && !offer.version.pre.is_empty() {
                return Ok(None);
            }
            offer
        }
    };
    Ok((offer.version.cmp_precedence(current).is_gt()).then_some(offer))
}

fn drop_others(folder: &Path, keep: &str) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten().filter(|entry| entry.file_name() != keep) {
        let _ = std::fs::remove_dir_all(entry.path());
    }
}

fn length(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |found| found.len())
}

fn take_away(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(format!("{}: {error}", path.display())),
        _ => Ok(()),
    }
}

fn from_somewhere(
    fetch: &dyn Fetch,
    offer: &Offer,
    mirrors: &[String],
    part: &Path,
    checked: &dyn Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let mirrored = mirrors.iter().filter(|_| offer.url.starts_with("https://github.com/"));
    let urls = std::iter::once(offer.url.clone()).chain(mirrored.map(|mirror| format!("{mirror}{}", offer.url)));
    let mut trouble = "there is nowhere to ask".to_owned();
    for url in urls {
        loop {
            let resumed = length(part) > 0;
            let fetched = fetch.file(&url, part, length(part), signed::MOST);
            let verdict = checked(part);
            match (fetched, verdict) {
                (_, Ok(())) => return Ok(()),
                (Err(error), Err(_)) => {
                    trouble = error;
                    break;
                }
                (Ok(()), Err(error)) => {
                    take_away(part)?;
                    trouble = error;
                    if !resumed {
                        break;
                    }
                }
            }
        }
    }
    Err(trouble)
}

pub fn download(
    fetch: &dyn Fetch,
    offer: &Offer,
    mirrors: &[String],
    public_key: &str,
    folder: &Path,
) -> Result<PathBuf, String> {
    let version = offer.version.to_string();
    signed::check_comment(&offer.signature, &version)?;
    let name = offer
        .file_name()
        .filter(|name| !cfg!(windows) || name.to_ascii_lowercase().ends_with(".exe"))
        .ok_or("the package has no usable name")?;
    let here = folder.join(&version);
    drop_others(folder, &version);
    files::folder(&here).map_err(|error| format!("{}: {error}", here.display()))?;
    let (done, part, about) = (here.join(name), here.join(PART), here.join(ABOUT));
    let checked = |file: &Path| signed::verify(file, &offer.signature, public_key, &version);
    if done.is_file() {
        if checked(&done).is_ok() {
            return Ok(done);
        }
        take_away(&done)?;
    }
    if !part.is_file() || checked(&part).is_err() {
        let wanted = About { url: offer.url.clone(), signature: offer.signature.clone() };
        if files::read::<About>(&about).ok().flatten().as_ref() != Some(&wanted) {
            take_away(&part)?;
            files::write(&about, &wanted).map_err(|error| format!("{}: {error}", about.display()))?;
        }
        from_somewhere(fetch, offer, mirrors, &part, &checked)?;
    }
    std::fs::rename(&part, &done).map_err(|error| format!("{}: {error}", done.display()))?;
    Ok(done)
}

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use fuyu_system_desktop::apps::{Installed, Source};

const MAX_DEPTH: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    pub path: String,
    pub folder: String,
    pub source: Source,
    pub file: String,
    pub program: Option<String>,
    pub same: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walked {
    pub path: PathBuf,
    pub stem: String,
    pub folder: String,
}

pub fn walk(root: &Path, extensions: &[&str], bundles: bool) -> Vec<Walked> {
    let mut found = Vec::new();
    let mut folders = vec![(root.to_owned(), Vec::new())];
    while let Some((folder, above)) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            if let Some(extension) = extension_of(&name, extensions) {
                let fits = kind.is_symlink() || kind.is_dir() == bundles;
                let stem = name[..name.len() - extension.len() - 1].trim();
                if fits && !stem.is_empty() {
                    found.push(Walked {
                        path: entry.path(),
                        stem: stem.to_owned(),
                        folder: above.join(" / "),
                    });
                }
            } else if kind.is_dir() && above.len() + 1 < MAX_DEPTH {
                let mut below = above.clone();
                below.push(name);
                folders.push((entry.path(), below));
            }
        }
    }
    found.sort_by_cached_key(|one| (one.path.components().count(), one.path.clone()));
    found
}

pub fn extension_of<'a>(name: &str, extensions: &[&'a str]) -> Option<&'a str> {
    let (stem, end) = name.rsplit_once('.')?;
    let known = extensions
        .iter()
        .find(|extension| extension.eq_ignore_ascii_case(end));
    known.copied().filter(|_| !stem.is_empty())
}

pub fn tidy(found: Vec<Found>, order: impl Fn(&str) -> Vec<u8>) -> Vec<Installed> {
    let mut kept: Vec<Installed> = Vec::with_capacity(found.len());
    let mut programs = HashMap::new();
    let mut places = HashMap::new();
    for one in found {
        let bundled = one.source == Source::Store;
        if !bundled && (is_noise(&one.name) || is_noise(&one.file)) {
            continue;
        }
        let program = one.same.map(|same| same.to_lowercase());
        let place = (!bundled).then(|| (one.name.to_lowercase(), one.folder.to_lowercase()));
        let known = program
            .as_ref()
            .and_then(|program| programs.get(program))
            .or_else(|| place.as_ref().and_then(|place| places.get(place)))
            .copied();
        let at = known.unwrap_or(kept.len());
        if let Some(program) = program {
            programs.entry(program).or_insert(at);
        }
        if let Some(place) = place {
            places.entry(place).or_insert(at);
        }
        let mut names = vec![one.file];
        names.extend(one.program);
        if known.is_some() {
            names.push(one.name);
        } else {
            kept.push(Installed {
                name: one.name,
                path: one.path,
                folder: one.folder,
                source: one.source,
                aliases: Vec::new(),
            });
        }
        kept[at].aliases.extend(names);
    }
    for one in &mut kept {
        let mut seen = HashSet::from([one.name.to_lowercase()]);
        one.aliases
            .retain(|alias| !alias.is_empty() && seen.insert(alias.to_lowercase()));
    }
    kept.sort_by_cached_key(|one| (order(&one.name), one.folder.clone(), one.path.clone()));
    kept
}

fn is_noise(name: &str) -> bool {
    let name = name.to_lowercase();
    let starts = ["uninstall", "卸载", "帮助"];
    let ends = ["卸载", "帮助", "网站"];
    let words: [(&str, bool, bool); 14] = [
        ("uninstall", false, true),
        ("readme", false, false),
        ("read me", false, false),
        ("help and", true, false),
        ("help for", true, false),
        ("help file", true, false),
        ("help", false, true),
        ("website", false, true),
        ("licence", true, false),
        ("license", true, false),
        ("licence", false, true),
        ("license", false, true),
        ("licence agreement", false, true),
        ("license agreement", false, true),
    ];
    starts.iter().any(|start| name.starts_with(start))
        || ends.iter().any(|end| name.ends_with(end))
        || words
            .iter()
            .any(|(word, first, last)| has_word(&name, word, *first, *last))
}

fn has_word(name: &str, word: &str, first: bool, last: bool) -> bool {
    let is_letter = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    name.match_indices(word).any(|(at, _)| {
        let (before, after) = (&name[..at], &name[at + word.len()..]);
        let placed = (!first || before.is_empty()) && (!last || after.is_empty());
        placed && !before.ends_with(is_letter) && !after.starts_with(is_letter)
    })
}

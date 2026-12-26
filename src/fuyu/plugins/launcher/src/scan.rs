use std::collections::BTreeSet;
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::{At, Kind};

use crate::model::{Entry, MAX_EXTRA, full_folder, key};
use crate::services::Fs;

const MAX_DEPTH: usize = 3;

fn extension<'a>(name: &str, system: &'a [&str]) -> Option<&'a str> {
    let (stem, end) = name.rsplit_once('.')?;
    system.iter().copied().find(|one| !stem.is_empty() && one.eq_ignore_ascii_case(end))
}

fn has_word(name: &str, word: &str, first: bool, last: bool) -> bool {
    let letter = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    name.match_indices(word).any(|(at, _)| {
        let (before, after) = (&name[..at], &name[at + word.len()..]);
        let placed = (!first || before.is_empty()) && (!last || after.is_empty());
        placed && !before.ends_with(letter) && !after.starts_with(letter)
    })
}

pub fn is_noise(name: &str) -> bool {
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
        || words.iter().any(|(word, first, last)| has_word(&name, word, *first, *last))
}

async fn walk(fs: &dyn Fs, root: &str, mac: bool, seen: &mut BTreeSet<String>, found: &mut Vec<Entry>) {
    let extensions: &[&str] = if mac { &["app"] } else { &["lnk", "url", "exe"] };
    let mut folders = vec![(root.to_owned(), Vec::<String>::new())];
    let mut next = 0;
    while next < folders.len() && found.len() < MAX_EXTRA {
        let (path, above) = folders[next].clone();
        next += 1;
        let Ok(listing) = fs.list(Caller::default(), At { path: path.clone() }).await else { continue };
        let base = path.trim_end_matches('/');
        for entry in listing.entries {
            if entry.name.starts_with('.') || found.len() >= MAX_EXTRA {
                continue;
            }
            let full = format!("{base}/{}", entry.name);
            if let Some(extension) = extension(&entry.name, extensions) {
                let fits = entry.kind == Kind::Link || (entry.kind == Kind::Dir) == mac;
                let name = entry.name[..entry.name.len() - extension.len() - 1].trim();
                if fits && !name.is_empty() && !is_noise(name) && seen.insert(key(&full)) {
                    let mut one = Entry::new(full, name, above.join(" / "), &[]);
                    one.extra = true;
                    found.push(one);
                }
            } else if entry.kind == Kind::Dir && above.len() + 1 < MAX_DEPTH {
                let mut below = above.clone();
                below.push(entry.name);
                folders.push((full, below));
            }
        }
    }
}

pub async fn scan(fs: Arc<dyn Fs>, folders: Vec<String>, system: String) -> (Option<String>, Vec<Entry>) {
    let home = fs.known_dirs(Caller::default(), ()).await.ok().and_then(|known| known.home);
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for folder in &folders {
        walk(&*fs, &full_folder(folder, home.as_deref()), system == "macos", &mut seen, &mut found).await;
    }
    found.sort_by_cached_key(|one| (one.name.to_lowercase(), one.folder.to_lowercase(), one.path.clone()));
    (home, found)
}

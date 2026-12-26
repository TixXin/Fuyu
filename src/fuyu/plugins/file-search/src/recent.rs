use std::cmp::Reverse;

use fuyu_plugin::api::Caller;
use fuyu_plugin::collect;
use fuyu_system_data::fs::{Kind, Stat, State};
use fuyu_system_data::scan::{Tree, TreePage};

use crate::model::{Hit, RECENT, ignored};
use crate::tools::{Services, known};

const CANDIDATES: usize = 32;

struct Seen {
    hit: Hit,
    modified_ms: i64,
}

fn newest(mut seen: Vec<Seen>) -> Vec<Seen> {
    seen.sort_by_key(|one| Reverse(one.modified_ms));
    seen.truncate(CANDIDATES);
    seen
}

async fn list(services: &Services, folder: &str) -> Vec<Seen> {
    let (out, pages) = collect::<TreePage>();
    let request = Tree { path: folder.to_owned(), max_depth: 1, folders: true, ..Tree::default() };
    if let Err(failure) = services.scan.tree(Caller::default(), request, out).await {
        eprintln!("a folder of recent files could not be listed: {}", failure.code);
        return Vec::new();
    }
    let entries = pages.take().unwrap_or_default().into_iter().flat_map(|page| page.entries);
    let seen = entries.filter(|entry| !ignored(&entry.path)).map(|entry| Seen {
        hit: Hit { path: format!("{folder}/{}", entry.path), dir: entry.dir },
        modified_ms: i64::try_from(entry.modified_ms).unwrap_or(i64::MAX),
    });
    newest(seen.collect())
}

pub async fn recent(services: Services, opened: Vec<Hit>) -> (Vec<Hit>, Vec<String>) {
    let dirs = known(&services).await;
    let mut folders: Vec<String> = Vec::new();
    for folder in [dirs.desktop, dirs.downloads, dirs.documents].into_iter().flatten() {
        let folder = folder.trim_end_matches('/').to_owned();
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    let mut found = Vec::new();
    for folder in &folders {
        found.extend(list(&services, folder).await);
    }
    let mut found = newest(found);
    let paths: Vec<String> = opened.iter().map(|hit| &hit.path).chain(found.iter().map(|one| &one.hit.path)).cloned().collect();
    let statuses = match paths.is_empty() {
        true => Vec::new(),
        false => services.fs.stat(Caller::default(), Stat { paths: paths.clone() }).await.unwrap_or_default(),
    };
    let status = |path: &str| paths.iter().position(|known| known == path).and_then(|at| statuses.get(at));
    let missing = |path: &str| status(path).is_some_and(|status| status.state == State::Missing);
    let (gone, opened): (Vec<Hit>, Vec<Hit>) = opened.into_iter().partition(|hit| missing(&hit.path));
    found.retain(|one| !missing(&one.hit.path));
    for one in &mut found {
        if let Some(status) = status(&one.hit.path).filter(|status| status.state == State::Present) {
            one.hit.dir = status.kind == Some(Kind::Dir);
            one.modified_ms = status.modified_ms.unwrap_or(one.modified_ms);
        }
    }
    let mut shown: Vec<Hit> = Vec::new();
    for hit in opened.into_iter().chain(newest(found).into_iter().map(|one| one.hit)) {
        if shown.len() < RECENT && !shown.iter().any(|known| known.path == hit.path) {
            shown.push(hit);
        }
    }
    (shown, gone.into_iter().map(|hit| hit.path).collect())
}

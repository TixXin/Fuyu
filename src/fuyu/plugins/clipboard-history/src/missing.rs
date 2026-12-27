use std::sync::Arc;

use fuyu_system_data::fs::{Fs, Stat, State};

use crate::book::Book;

pub fn is_remote_path(path: &str) -> bool {
    path.starts_with("//") || path.starts_with(r"\\") || path.starts_with("/Volumes/")
}

pub fn to_check(book: &Book) -> Vec<(String, Vec<String>)> {
    let copied = book.items.iter().filter_map(|item| Some((&item.id, item.files.as_ref()?)));
    copied.filter(|(_, paths)| !paths.iter().any(|path| is_remote_path(path))).map(|(id, paths)| (id.clone(), paths.clone())).collect()
}

pub async fn look(fs: Arc<dyn Fs>, files: Vec<(String, Vec<String>)>) -> Vec<(String, bool)> {
    let mut found = Vec::new();
    for (id, paths) in files {
        let request = Stat::new(paths);
        let Ok(states) = fs.stat(Default::default(), request).await else {
            continue;
        };
        let gone = !states.is_empty() && states.iter().all(|status| status.state == State::Missing);
        found.push((id, gone));
    }
    found
}

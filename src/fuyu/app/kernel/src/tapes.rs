use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::files;

const MOST: usize = 3;
const RUN: &str = "run";
const KEPT: &str = "veiled";
const UNVEILED: &str = "tape";

fn below(folder: &Path, ending: &str) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut paths: Vec<PathBuf> = entries
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|found| found == ending))
        .collect();
    paths.sort_unstable();
    paths.reverse();
    paths
}

pub fn new_run(folder: &Path) -> PathBuf {
    folder.join(format!("{}.{RUN}", files::unused_name()))
}

pub fn keep(run: &Path) {
    if fs::metadata(run).is_ok_and(|meta| meta.len() > 0) {
        let _ = fs::rename(run, run.with_extension(KEPT));
    }
}

pub fn kept(folder: &Path) -> Vec<PathBuf> {
    below(folder, KEPT)
}

pub fn tidy(folder: &Path, own: Option<&Path>) {
    let runs = below(folder, RUN)
        .into_iter()
        .filter(|path| Some(path.as_path()) != own);
    let old = below(folder, UNVEILED);
    for path in runs.chain(old).chain(kept(folder).into_iter().skip(MOST)) {
        let _ = fs::remove_file(path);
    }
}

pub fn tidy_all(folder: &Path) {
    let folders = |folder: &Path| {
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        entries.map(|entry| entry.path()).collect::<Vec<_>>()
    };
    for plugin in folders(folder).iter().flat_map(|author| folders(author)) {
        tidy(&plugin, None);
    }
}

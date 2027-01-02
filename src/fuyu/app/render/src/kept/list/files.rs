use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
};

use app_kit::list::RowFiles;
use gpui::{AppContext, Context, SharedString, Task};

use super::ById;
use crate::page::Page;

const MAX_KNOWN_FILES: usize = 1024;
const MAX_PROBES_IN_FLIGHT: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FileKind {
    Checking,
    File,
    Dir,
    Missing,
}

#[derive(Default)]
pub(super) struct FileProbes {
    known: HashMap<PathBuf, FileKind>,
    queued: HashSet<PathBuf>,
    queue: VecDeque<PathBuf>,
    busy: [bool; MAX_PROBES_IN_FLIGHT],
}

impl FileProbes {
    pub(super) fn kind(&self, path: &Path) -> FileKind {
        self.known.get(path).copied().unwrap_or(FileKind::Checking)
    }

    fn trim(&mut self, files: &ById) {
        if self.known.len() < MAX_KNOWN_FILES {
            return;
        }
        let active: HashSet<PathBuf> = files
            .borrow()
            .values()
            .flat_map(|row| &row.files)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .collect();
        self.known.retain(|path, _| active.contains(path));
        self.queued.retain(|path| active.contains(path));
        self.queue.retain(|path| active.contains(path));
    }

    fn enqueue(&mut self, path: PathBuf) {
        if !path.is_absolute() || self.queued.contains(&path) {
            return;
        }
        match self.known.get(&path).copied() {
            Some(FileKind::File | FileKind::Dir | FileKind::Checking) => return,
            Some(FileKind::Missing) => {}
            None => {
                if self.known.len() >= MAX_KNOWN_FILES {
                    return;
                }
                self.known.insert(path.clone(), FileKind::Checking);
            }
        }
        if self.queue.len() < MAX_KNOWN_FILES {
            self.queued.insert(path.clone());
            self.queue.push_back(path);
        }
    }
}

#[derive(Default)]
pub(super) struct FileProber {
    state: Rc<RefCell<FileProbes>>,
    workers: [Option<Task<()>>; MAX_PROBES_IN_FLIGHT],
}

impl FileProber {
    pub(super) fn state(&self) -> Rc<RefCell<FileProbes>> {
        Rc::clone(&self.state)
    }

    pub(super) fn probe(
        &mut self,
        paths: impl IntoIterator<Item = PathBuf>,
        files: &ById,
        cx: &mut Context<Page>,
    ) {
        {
            let mut state = self.state.borrow_mut();
            state.trim(files);
            for path in paths {
                state.enqueue(path);
            }
            if state.queue.is_empty() {
                return;
            }
        }
        for slot in 0..MAX_PROBES_IN_FLIGHT {
            let start = {
                let mut state = self.state.borrow_mut();
                if state.busy[slot] || state.queue.is_empty() {
                    false
                } else {
                    state.busy[slot] = true;
                    true
                }
            };
            if start {
                let state = Rc::clone(&self.state);
                self.workers[slot] = Some(cx.spawn(async move |_, cx| {
                    loop {
                        let next = {
                            let mut state = state.borrow_mut();
                            let next = state.queue.pop_front();
                            if next.is_none() {
                                state.busy[slot] = false;
                            }
                            next
                        };
                        let Some(path) = next else {
                            break;
                        };
                        let check = path.clone();
                        let kind = cx
                            .background_spawn(async move { probe_path(&check) })
                            .await;
                        let mut state = state.borrow_mut();
                        state.queued.remove(&path);
                        if let Some(entry) = state.known.get_mut(&path) {
                            *entry = kind;
                        }
                    }
                }));
            }
        }
    }
}

fn probe_path(path: &Path) -> FileKind {
    match path.metadata() {
        Ok(about) if about.is_dir() => FileKind::Dir,
        Ok(_) => FileKind::File,
        Err(_) => FileKind::Missing,
    }
}

pub(super) fn dragged(
    files: &ById,
    probes: &RefCell<FileProbes>,
    rows: &[SharedString],
) -> Vec<(PathBuf, bool)> {
    let files = files.borrow();
    let probes = probes.borrow();
    rows.iter()
        .filter_map(|id| files.get(id))
        .flat_map(|row| &row.files)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .filter_map(|path| match probes.kind(&path) {
            FileKind::Missing => None,
            FileKind::Dir => Some((path, true)),
            FileKind::Checking | FileKind::File => Some((path, false)),
        })
        .collect()
}

pub(super) fn row_files(files: ById, probes: Rc<RefCell<FileProbes>>) -> RowFiles {
    Rc::new(move |rows, _, _| dragged(&files, &probes, rows))
}

use std::{
    cell::Cell,
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, Weak},
};

use futures::{StreamExt, channel::mpsc::{UnboundedSender, unbounded}};
use gpui::App;
use tempfile::TempDir;

pub(super) struct Folders {
    waiting: Mutex<Option<HashMap<PathBuf, TempDir>>>,
    discard: UnboundedSender<TempDir>,
}

impl Folders {
    pub(super) fn start(cx: &mut App) -> Arc<Self> {
        let (discard, mut discarded) = unbounded::<TempDir>();
        let task = cx.background_executor().spawn(async move {
            while let Some(dir) = discarded.next().await {
                if let Err(error) = dir.close() {
                    log::warn!("could not remove a package preview: {error}");
                }
            }
        });
        let folders = Arc::new(Self { waiting: Mutex::new(Some(HashMap::new())), discard });
        let closing = Cell::new(Some((Arc::clone(&folders), task)));
        cx.on_app_quit(move |_| {
            let drain = closing.take().map(|(folders, task)| {
                folders.stop();
                task
            });
            async move {
                if let Some(task) = drain {
                    task.await;
                }
            }
        }).detach();
        folders
    }

    pub(super) fn stop(&self) {
        let waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(waiting) = waiting {
            for dir in waiting.into_values() {
                drop(self.discard.unbounded_send(dir));
            }
        }
    }

    pub(super) fn stopped(&self) -> bool {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner).is_none()
    }

    fn take(&self, path: &Path) -> Option<TempDir> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner).as_mut()?.remove(path)
    }
}

pub(super) struct Folder {
    pub(super) path: PathBuf,
    owned: Option<TempDir>,
    folders: Weak<Folders>,
}

impl Folder {
    pub(super) fn new(dir: TempDir) -> Self {
        Self { path: dir.path().to_owned(), owned: Some(dir), folders: Weak::new() }
    }

    pub(super) fn hold(&mut self, folders: &Arc<Folders>) -> bool {
        let mut waiting = folders.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(waiting) = waiting.as_mut() else { return false };
        let Some(dir) = self.owned.take() else { return false };
        waiting.insert(self.path.clone(), dir);
        self.folders = Arc::downgrade(folders);
        true
    }

    pub(super) fn claim(&mut self) -> bool {
        if self.owned.is_none() && let Some(folders) = self.folders.upgrade() {
            self.owned = folders.take(&self.path);
        }
        self.owned.is_some()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if let Some(folders) = self.folders.upgrade()
            && let Some(dir) = self.owned.take().or_else(|| folders.take(&self.path))
        {
            drop(folders.discard.unbounded_send(dir));
        }
    }
}

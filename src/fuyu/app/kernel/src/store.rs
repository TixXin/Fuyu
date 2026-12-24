use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use tokio::sync::Notify;

use crate::{files, lock};

type Complains = Arc<dyn Fn(&Path, &io::Error) + Send + Sync>;

struct Inner {
    pending: Mutex<HashMap<PathBuf, Arc<Vec<u8>>>>,
    bell: Notify,
    writing: tokio::sync::Mutex<()>,
    complains: Complains,
}

#[derive(Clone)]
pub(crate) struct Store(Arc<Inner>);

impl Store {
    pub fn new(after: Duration, complains: Complains) -> Self {
        let inner = Arc::new(Inner {
            pending: Mutex::default(),
            bell: Notify::new(),
            writing: tokio::sync::Mutex::new(()),
            complains,
        });
        let weak = Arc::downgrade(&inner);
        tokio::spawn(async move {
            while let Some(inner) = weak.upgrade() {
                let idle = lock(&inner.pending).is_empty();
                if idle {
                    let _ =
                        tokio::time::timeout(Duration::from_secs(5), inner.bell.notified()).await;
                }
                drop(inner);
                tokio::time::sleep(after).await;
                if let Some(inner) = weak.upgrade() {
                    Store(inner).flush().await;
                }
            }
        });
        Self(inner)
    }

    pub fn put(&self, path: PathBuf, bytes: Vec<u8>) {
        lock(&self.0.pending).insert(path, Arc::new(bytes));
        self.0.bell.notify_one();
    }

    pub fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
        if let Some(bytes) = lock(&self.0.pending).get(path) {
            return Ok(Some(bytes.to_vec()));
        }
        files::read(path)
    }

    pub async fn flush(&self) {
        let _one_at_a_time = self.0.writing.lock().await;
        let all: Vec<(PathBuf, Arc<Vec<u8>>)> = lock(&self.0.pending)
            .iter()
            .map(|(path, bytes)| (path.clone(), Arc::clone(bytes)))
            .collect();
        if all.is_empty() {
            return;
        }
        let inner = Arc::clone(&self.0);
        let work = tokio::task::spawn_blocking(move || {
            for (path, bytes) in all {
                match files::write(&path, &bytes) {
                    Ok(()) => {
                        let mut pending = lock(&inner.pending);
                        if pending
                            .get(&path)
                            .is_some_and(|now| Arc::ptr_eq(now, &bytes))
                        {
                            pending.remove(&path);
                        }
                    }
                    Err(error) => (inner.complains)(&path, &error),
                }
            }
        });
        let _ = work.await;
    }

    pub async fn forget(&self, folder: &Path) {
        let _one_at_a_time = self.0.writing.lock().await;
        lock(&self.0.pending).retain(|path, _| !path.starts_with(folder));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_newest_bytes_are_read_at_once_and_written_soon() {
        let home = tempfile::tempdir().unwrap();
        let failed = Arc::new(Mutex::new(0));
        let count = Arc::clone(&failed);
        let store = Store::new(
            Duration::from_millis(20),
            Arc::new(move |_, _| *lock(&count) += 1),
        );
        let path = home.path().join("a/state.json");
        store.put(path.clone(), b"1".to_vec());
        store.put(path.clone(), b"2".to_vec());
        assert_eq!(store.read(&path).unwrap().unwrap(), b"2");
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(std::fs::read(&path).unwrap(), b"2");

        let blocked = home.path().join("a/state.json/inner");
        store.put(blocked.clone(), b"x".to_vec());
        store.flush().await;
        assert!(*lock(&failed) > 0);
        assert_eq!(store.read(&blocked).unwrap().unwrap(), b"x");
        store.forget(home.path()).await;
        assert!(lock(&store.0.pending).is_empty());
    }
}

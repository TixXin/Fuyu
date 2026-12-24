use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use tokio::{sync::Notify, task::AbortHandle};

use crate::{files, lock};

const AFTER_FAILURE: Duration = Duration::from_secs(30);

type Complains = Arc<dyn Fn(&Path, &io::Error) + Send + Sync>;

struct Inner {
    pending: Mutex<HashMap<PathBuf, Arc<Vec<u8>>>>,
    bell: Notify,
    writing: tokio::sync::Mutex<()>,
    complains: Complains,
}

pub(crate) struct Store {
    inner: Arc<Inner>,
    writer: AbortHandle,
}

impl Drop for Store {
    fn drop(&mut self) {
        self.writer.abort();
    }
}

impl Store {
    pub fn new(after: Duration, complains: Complains) -> Self {
        let inner = Arc::new(Inner {
            pending: Mutex::default(),
            bell: Notify::new(),
            writing: tokio::sync::Mutex::new(()),
            complains,
        });
        let writes = Arc::clone(&inner);
        let writer = tokio::spawn(async move {
            loop {
                writes.bell.notified().await;
                tokio::time::sleep(after).await;
                while !flush(&writes).await {
                    tokio::time::sleep(AFTER_FAILURE).await;
                }
            }
        });
        Self {
            inner,
            writer: writer.abort_handle(),
        }
    }

    pub fn put(&self, path: PathBuf, bytes: Vec<u8>) {
        lock(&self.inner.pending).insert(path, Arc::new(bytes));
        self.inner.bell.notify_one();
    }

    pub fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
        if let Some(bytes) = lock(&self.inner.pending).get(path) {
            return Ok(Some(bytes.to_vec()));
        }
        files::read(path)
    }

    pub async fn flush(&self) {
        flush(&self.inner).await;
    }

    pub async fn forget(&self, folder: &Path) {
        let _one_at_a_time = self.inner.writing.lock().await;
        lock(&self.inner.pending).retain(|path, _| !path.starts_with(folder));
    }
}

async fn flush(inner: &Arc<Inner>) -> bool {
    let _one_at_a_time = inner.writing.lock().await;
    let all: Vec<(PathBuf, Arc<Vec<u8>>)> = lock(&inner.pending)
        .iter()
        .map(|(path, bytes)| (path.clone(), Arc::clone(bytes)))
        .collect();
    if all.is_empty() {
        return true;
    }
    let inner = Arc::clone(inner);
    let work = tokio::task::spawn_blocking(move || {
        let mut whole = true;
        for (path, bytes) in all {
            if let Err(error) = files::write(&path, &bytes) {
                (inner.complains)(&path, &error);
                whole = false;
                continue;
            }
            let mut pending = lock(&inner.pending);
            if pending
                .get(&path)
                .is_some_and(|now| Arc::ptr_eq(now, &bytes))
            {
                pending.remove(&path);
            }
        }
        whole
    });
    work.await.unwrap_or(false)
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
        assert!(lock(&store.inner.pending).is_empty());
    }
}

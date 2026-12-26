use std::{
    collections::{HashMap, HashSet},
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use tokio::{sync::Notify, task::AbortHandle};

use crate::{files, lock};

const AFTER_FAILURE: Duration = Duration::from_secs(30);

const LOG_LIMIT: u64 = 128 << 10;

const AT_ONCE: usize = 8;

type Complains = Arc<dyn Fn(&Path, &io::Error) + Send + Sync>;
pub(crate) type Turns = Arc<dyn Fn(&Path, bool) + Send + Sync>;
type Late = Arc<dyn Fn() -> Option<Vec<u8>> + Send + Sync>;

struct Inner {
    pending: Mutex<HashMap<PathBuf, Arc<Vec<u8>>>>,
    late: Mutex<HashMap<PathBuf, Late>>,
    lines: Mutex<HashMap<PathBuf, String>>,
    bell: Notify,
    writing: tokio::sync::Mutex<()>,
    failing: Mutex<HashSet<PathBuf>>,
    complains: Complains,
    turns: Turns,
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
    pub fn new(after: Duration, complains: Complains, turns: Turns) -> Self {
        let inner = Arc::new(Inner {
            pending: Mutex::default(),
            late: Mutex::default(),
            lines: Mutex::default(),
            bell: Notify::new(),
            writing: tokio::sync::Mutex::new(()),
            failing: Mutex::default(),
            complains,
            turns,
        });
        let writes = Arc::clone(&inner);
        let writer = tokio::spawn(async move {
            loop {
                writes.bell.notified().await;
                tokio::time::sleep(after).await;
                while !flush(&writes, None).await {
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

    pub fn later(&self, path: PathBuf, make: impl Fn() -> Option<Vec<u8>> + Send + Sync + 'static) {
        lock(&self.inner.late).insert(path, Arc::new(make));
        self.inner.bell.notify_one();
    }

    pub fn append(&self, path: PathBuf, line: &str) {
        let mut lines = lock(&self.inner.lines);
        let waiting = lines.entry(path).or_default();
        waiting.push_str(line);
        waiting.push('\n');
        if waiting.len() as u64 > LOG_LIMIT {
            keep_the_end(waiting, LOG_LIMIT as usize / 2);
        }
        self.inner.bell.notify_one();
    }

    pub fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
        if let Some(bytes) = lock(&self.inner.pending).get(path) {
            return Ok(Some(bytes.to_vec()));
        }
        files::read(path)
    }

    pub async fn flush(&self) {
        flush(&self.inner, None).await;
    }

    pub async fn flush_for(&self, folder: &Path) -> Result<(), String> {
        let saved = flush(&self.inner, Some(folder)).await;
        let pending = lock(&self.inner.pending);
        if !saved || pending.keys().any(|path| path.starts_with(folder)) {
            return Err("its latest state could not be saved".into());
        }
        Ok(())
    }

    pub async fn flush_checked(&self) -> Result<(), String> {
        if flush(&self.inner, None).await {
            Ok(())
        } else {
            Err("pending plugin data could not be written".into())
        }
    }

    pub async fn forget(&self, folder: &Path) {
        let _one_at_a_time = self.inner.writing.lock().await;
        lock(&self.inner.pending).retain(|path, _| !path.starts_with(folder));
        lock(&self.inner.late).retain(|path, _| !path.starts_with(folder));
        lock(&self.inner.lines).retain(|path, _| !path.starts_with(folder));
        let failing: Vec<PathBuf> = lock(&self.inner.failing)
            .extract_if(|path| path.starts_with(folder))
            .collect();
        for path in failing {
            (self.inner.turns)(&path, true);
        }
    }
}

fn keep_the_end(text: &mut String, most: usize) {
    let cut = text.ceil_char_boundary(text.len() - most);
    let line = text[cut..].find('\n').map(|at| cut + at + 1);
    let from = line.filter(|from| *from < text.len()).unwrap_or(cut);
    text.drain(..from);
}

fn append(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    if std::fs::metadata(path).is_ok_and(|meta| meta.len() + text.len() as u64 > LOG_LIMIT) {
        std::fs::rename(path, path.with_extension("old.log"))?;
    }
    let mut file = files::private().append(true).open(path)?;
    io::Write::write_all(&mut file, text.as_bytes())
}

async fn flush(inner: &Arc<Inner>, folder: Option<&Path>) -> bool {
    let _one_at_a_time = inner.writing.lock().await;
    let included = |path: &Path| folder.is_none_or(|folder| path.starts_with(folder));
    let late: Vec<_> = lock(&inner.late)
        .extract_if(|path, _| included(path))
        .collect();
    for (path, make) in late {
        if let Some(bytes) = make() {
            lock(&inner.pending).insert(path, Arc::new(bytes));
        }
    }
    let lines: Vec<_> = lock(&inner.lines)
        .extract_if(|path, _| included(path))
        .collect();
    let all: Vec<(PathBuf, Arc<Vec<u8>>)> = lock(&inner.pending)
        .iter()
        .filter(|(path, _)| included(path))
        .map(|(path, bytes)| (path.clone(), Arc::clone(bytes)))
        .collect();
    if all.is_empty() && lines.is_empty() {
        return true;
    }
    let inner = Arc::clone(inner);
    let work = tokio::task::spawn_blocking(move || {
        for (path, text) in lines {
            if let Err(error) = append(&path, &text) {
                (inner.complains)(&path, &error);
            }
        }
        write_all(&inner, &all)
    });
    work.await.unwrap_or(false)
}

fn write_all(inner: &Inner, all: &[(PathBuf, Arc<Vec<u8>>)]) -> bool {
    let (next, whole) = (AtomicUsize::new(0), AtomicBool::new(true));
    let work = || {
        while let Some((path, bytes)) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
            if !write_one(inner, path, bytes) {
                whole.store(false, Ordering::Relaxed);
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..all.len().min(AT_ONCE) {
            let _ = std::thread::Builder::new().spawn_scoped(scope, work);
        }
        work();
    });
    whole.into_inner()
}

fn write_one(inner: &Inner, path: &Path, bytes: &Arc<Vec<u8>>) -> bool {
    let there = files::read(path).is_ok_and(|now| now.as_ref() == Some(&**bytes));
    if !there && let Err(error) = files::write(path, bytes) {
        (inner.complains)(path, &error);
        if lock(&inner.failing).insert(path.to_owned()) {
            (inner.turns)(path, false);
        }
        return false;
    }
    if lock(&inner.failing).remove(path) {
        (inner.turns)(path, true);
    }
    let mut pending = lock(&inner.pending);
    if pending.get(path).is_some_and(|now| Arc::ptr_eq(now, bytes)) {
        pending.remove(path);
    }
    true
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
            Arc::new(|_, _| {}),
        );
        let path = home.path().join("a/state.json");
        store.put(path.clone(), b"1".to_vec());
        store.put(path.clone(), b"2".to_vec());
        assert_eq!(store.read(&path).unwrap().unwrap(), b"2");
        let written = async {
            while !std::fs::read(&path).is_ok_and(|bytes| bytes == b"2") {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let limit = Duration::from_secs(60);
        tokio::time::timeout(limit, written).await.expect("waited 60 s for the file");

        let blocked = home.path().join("a/state.json/inner");
        store.put(blocked.clone(), b"x".to_vec());
        store.flush().await;
        assert!(*lock(&failed) > 0);
        assert_eq!(store.read(&blocked).unwrap().unwrap(), b"x");
        let log = home.path().join("logs/a.log");
        store.append(log.clone(), "one");
        store.append(log.clone(), "two");
        store.later(home.path().join("late"), || Some(b"made".to_vec()));
        store.flush().await;
        assert_eq!(std::fs::read(&log).unwrap(), b"one\ntwo\n");
        assert_eq!(std::fs::read(home.path().join("late")).unwrap(), b"made");
        std::fs::write(&log, vec![b'x'; LOG_LIMIT as usize + 1]).unwrap();
        store.append(log.clone(), "new");
        store.flush().await;
        assert_eq!(std::fs::read(&log).unwrap(), b"new\n");
        assert!(home.path().join("logs/a.old.log").exists());
        store.forget(home.path()).await;
        assert!(lock(&store.inner.pending).is_empty());
    }

    #[tokio::test]
    async fn a_file_that_fails_is_told_once_and_again_when_it_is_written() {
        let home = tempfile::tempdir().unwrap();
        let told: Arc<Mutex<Vec<bool>>> = Arc::default();
        let tells = Arc::clone(&told);
        let store = Store::new(
            Duration::from_secs(60),
            Arc::new(|_, _| {}),
            Arc::new(move |_, saved| lock(&tells).push(saved)),
        );
        let path = home.path().join("a/state.json");
        std::fs::create_dir_all(&path).unwrap();
        store.put(path.clone(), b"1".to_vec());
        store.flush().await;
        store.flush().await;
        assert_eq!(*lock(&told), [false]);
        std::fs::remove_dir(&path).unwrap();
        store.flush().await;
        store.put(path.clone(), b"2".to_vec());
        store.flush().await;
        assert_eq!(*lock(&told), [false, true]);
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        store.put(path, b"3".to_vec());
        store.flush().await;
        store.forget(home.path()).await;
        assert_eq!(*lock(&told), [false, true, false, true]);
    }

    #[tokio::test]
    async fn many_files_are_all_written_and_what_did_not_change_is_left_alone() {
        let home = tempfile::tempdir().unwrap();
        let store = Store::new(
            Duration::from_secs(60),
            Arc::new(|_, _| {}),
            Arc::new(|_, _| {}),
        );
        let path = |at: usize| home.path().join(format!("{at}/state.json"));
        let put = |changed: usize| {
            for at in 0..40 {
                let text = if at == changed { "new" } else { "same" };
                store.put(path(at), text.as_bytes().to_vec());
            }
        };
        let written = |at: usize| std::fs::metadata(path(at)).unwrap().modified().unwrap();
        put(40);
        store.flush().await;
        assert!((0..40).all(|at| std::fs::read(path(at)).unwrap() == b"same"));
        let before: Vec<_> = (0..40).map(written).collect();
        tokio::time::sleep(Duration::from_millis(30)).await;
        put(7);
        store.flush().await;
        assert_eq!(std::fs::read(path(7)).unwrap(), b"new");
        assert!((0..40).all(|at| (written(at) == before[at]) == (at != 7)));
        assert!(lock(&store.inner.pending).is_empty());
    }

    #[tokio::test]
    async fn a_burst_of_logs_keeps_the_newest_lines_and_caps_each_file() {
        let home = tempfile::tempdir().unwrap();
        let store = Store::new(
            Duration::from_secs(60),
            Arc::new(|_, _| {}),
            Arc::new(|_, _| {}),
        );
        let log = home.path().join("logs/burst.log");
        let chunk = "x".repeat(1000);
        for number in 0..200 {
            store.append(log.clone(), &format!("{number} {chunk}"));
        }
        store.append(log.clone(), "stopped: final crash reason");
        store.flush().await;
        let current = std::fs::read(&log).unwrap();
        let old = std::fs::read(log.with_extension("old.log")).unwrap_or_default();
        assert!(current.len() as u64 <= LOG_LIMIT, "{}", current.len());
        assert!(old.len() as u64 <= LOG_LIMIT, "{}", old.len());
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&old),
            String::from_utf8_lossy(&current)
        );
        assert!(combined.contains("stopped: final crash reason"));

        let huge_log = home.path().join("logs/huge.log");
        store.append(huge_log.clone(), &"y".repeat(LOG_LIMIT as usize * 2));
        store.flush().await;
        let written = std::fs::read(&huge_log).unwrap();
        assert!(written.len() as u64 <= LOG_LIMIT, "{}", written.len());
    }
}

mod connection;
mod service;

use std::{
    collections::HashMap,
    path::{Component, Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use app_system_base::{
    Error, Result,
    events::Events,
    oneshot,
    path::{from_slash, to_slash},
};
use fuyu_system_data::db::{
    Changed, Changes, MAX_OPEN, MAX_PAGE_ROWS, Open, Opened, PAGE_ROWS, Page, SERVICE, Statement,
    TableChange,
};

pub use service::DbService;

use self::connection::Store;

const BUDGET: Duration = Duration::from_secs(10);
const LONG_BUDGET: Duration = Duration::from_secs(30);
const MEMORY: &str = ":memory:";

pub type DataDir = Arc<dyn Fn(&str) -> PathBuf + Send + Sync>;

type Job = Box<dyn FnOnce(&mut Store, &dyn Fn(&[TableChange])) + Send>;

struct File {
    jobs: Option<mpsc::Sender<Job>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for File {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take()
            && thread.thread().id() != thread::current().id()
        {
            let _ = thread.join();
        }
    }
}

struct Handle {
    owner: String,
    file: Arc<File>,
    key: u64,
}

#[derive(Default)]
struct Table {
    handles: HashMap<u64, Handle>,
    files: HashMap<PathBuf, (u64, Weak<File>)>,
}

struct Inner {
    data_dir: DataDir,
    events: Arc<dyn Events>,
    table: Mutex<Table>,
    next: AtomicU64,
}

#[derive(Clone)]
pub struct Db {
    inner: Arc<Inner>,
}

impl Db {
    pub fn new(data_dir: DataDir, events: Arc<dyn Events>) -> Self {
        let inner = Inner {
            data_dir,
            events,
            table: Mutex::default(),
            next: AtomicU64::new(1),
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    pub fn open(&self, owner: &str, open: &Open) -> Result<Opened> {
        let path = self.resolve(owner, &open.path)?;
        let mut table = self.inner.lock();
        if table
            .handles
            .values()
            .filter(|handle| handle.owner == owner)
            .count()
            >= MAX_OPEN
        {
            return Err(Error::busy(format!(
                "a plugin can hold {MAX_OPEN} databases open"
            )));
        }
        let shared = path.as_ref().and_then(|path| {
            let (key, file) = table.files.get(path)?;
            Some((*key, file.upgrade()?))
        });
        let (key, file, set_aside) = match shared {
            Some((key, file)) => (key, file, None),
            None => {
                let key = self.inner.next.fetch_add(1, Ordering::SeqCst);
                let (file, set_aside) = self.start(key, path.as_deref(), open.reset_if_damaged)?;
                let file = Arc::new(file);
                if let Some(path) = path {
                    table.files.insert(path, (key, Arc::downgrade(&file)));
                }
                (key, file, set_aside)
            }
        };
        let db = self.inner.next.fetch_add(1, Ordering::SeqCst);
        table.handles.insert(
            db,
            Handle {
                owner: owner.to_owned(),
                file,
                key,
            },
        );
        Ok(Opened {
            db,
            set_aside: set_aside.map(|path| to_slash(&path)),
        })
    }

    pub fn close(&self, owner: &str, db: u64) -> Result<()> {
        let handle = {
            let mut table = self.inner.lock();
            self.inner.find(&table, owner, db)?;
            table.handles.remove(&db)
        };
        drop(handle);
        Ok(())
    }

    pub fn release(&self, owner: &str) {
        let gone: Vec<Handle> = {
            let mut table = self.inner.lock();
            let ids: Vec<u64> = table
                .handles
                .iter()
                .filter(|(_, held)| held.owner == owner)
                .map(|(id, _)| *id)
                .collect();
            ids.iter()
                .filter_map(|id| table.handles.remove(id))
                .collect()
        };
        drop(gone);
    }

    pub async fn execute(&self, owner: &str, db: u64, statement: Statement) -> Result<Changes> {
        self.ask(owner, db, BUDGET, move |store| store.execute(&statement))
            .await
    }

    pub async fn transaction(
        &self,
        owner: &str,
        db: u64,
        statements: Vec<Statement>,
    ) -> Result<Vec<Changes>> {
        self.ask(owner, db, LONG_BUDGET, move |store| {
            store.transaction(&statements)
        })
        .await
    }

    pub async fn query(
        &self,
        owner: &str,
        db: u64,
        statement: Statement,
        page_rows: u32,
        send: impl FnMut(Page) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        let rows = match page_rows {
            0 => PAGE_ROWS,
            wanted => wanted.min(MAX_PAGE_ROWS),
        };
        self.ask(owner, db, LONG_BUDGET, move |store| {
            store.query(&statement, rows as usize, send)
        })
        .await
    }

    async fn ask<T: Send + 'static>(
        &self,
        owner: &str,
        db: u64,
        budget: Duration,
        work: impl FnOnce(&mut Store) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let file = Arc::clone(&self.inner.find(&self.inner.lock(), owner, db)?.file);
        let (give, take) = oneshot::channel();
        let job: Job = Box::new(move |store, tell| {
            if give.is_abandoned() {
                return;
            }
            let give = Arc::new(Mutex::new(Some(give)));
            let watched = Arc::clone(&give);
            store.limit(budget, move || {
                watched
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_ref()
                    .is_none_or(oneshot::Sender::is_abandoned)
            });
            let result = work(store);
            let (result, changes) = store.finish(result);
            tell(&changes);
            let give = give.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(give) = give {
                give.send(result);
            }
        });
        let sent = file
            .jobs
            .as_ref()
            .is_some_and(|jobs| jobs.send(job).is_ok());
        drop(file);
        if !sent {
            return Err(Error::gone("the database thread stopped"));
        }
        match take.await {
            Some(result) => result,
            None => Err(Error::failed("the database thread panicked")),
        }
    }

    fn start(&self, key: u64, path: Option<&Path>, reset: bool) -> Result<(File, Option<PathBuf>)> {
        if let Some(parent) = path.and_then(Path::parent) {
            std::fs::create_dir_all(parent)
                .map_err(|error| Error::failed(format!("{}: {error}", parent.display())))?;
        }
        let mut set_aside = None;
        let mut store = match connection::open(path) {
            Err(error) if reset && error.code == app_system_base::Code::Damaged => {
                let Some(path) = path else { return Err(error) };
                set_aside = Some(connection::set_aside(path)?);
                connection::open(Some(path))?
            }
            opened => opened?,
        };
        let (jobs, queue) = mpsc::channel::<Job>();
        let inner = Arc::downgrade(&self.inner);
        let thread = thread::Builder::new()
            .name("fuyu-db".into())
            .spawn(move || {
                let tell = |changes: &[TableChange]| {
                    if !changes.is_empty()
                        && let Some(inner) = inner.upgrade()
                    {
                        inner.tell(key, changes);
                    }
                };
                for job in queue {
                    job(&mut store, &tell);
                }
            })
            .map_err(|error| Error::failed(error.to_string()))?;
        Ok((
            File {
                jobs: Some(jobs),
                thread: Some(thread),
            },
            set_aside,
        ))
    }

    fn resolve(&self, owner: &str, path: &str) -> Result<Option<PathBuf>> {
        if path == MEMORY {
            return Ok(None);
        }
        if path.is_empty() {
            return Err(Error::invalid("a database needs a path"));
        }
        let wanted = from_slash(path);
        if wanted.is_absolute() {
            return Ok(Some(wanted));
        }
        if !wanted
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
        {
            return Err(Error::invalid(
                "a relative path stays inside the data folder",
            ));
        }
        Ok(Some((self.inner.data_dir)(owner).join(wanted)))
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, Table> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn find<'a>(&self, table: &'a Table, owner: &str, db: u64) -> Result<&'a Handle> {
        table
            .handles
            .get(&db)
            .filter(|handle| handle.owner == owner)
            .ok_or_else(|| Error::not_found(format!("database {db} is not open")))
    }

    fn tell(&self, key: u64, changes: &[TableChange]) {
        let listeners: Vec<(u64, String)> = self
            .lock()
            .handles
            .iter()
            .filter(|(_, handle)| handle.key == key)
            .map(|(db, handle)| (*db, handle.owner.clone()))
            .collect();
        for (db, owner) in listeners {
            let changed = Changed {
                db,
                tables: changes.to_vec(),
            };
            if let Ok(body) = serde_json::to_value(changed) {
                self.events.emit(&owner, SERVICE, "changed", body);
            }
        }
    }
}

#[cfg(test)]
mod tests;

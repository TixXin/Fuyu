mod connection;
mod frozen;
mod opened;
mod service;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use app_system_base::{
    Error, Result, files,
    flow::{Flow, hold},
    oneshot,
    path::{from_slash, to_slash},
    subscription::Subscription,
    trace::{Touch, Tracer, record_file},
};
use fuyu_system_base::Out;
use fuyu_system_data::db::{
    Changed, Changes, MAX_OPEN, MAX_PAGE_ROWS, Open, Opened, PAGE_ROWS, Page, Statement,
    TableChange,
};

pub use service::DbService;

use self::connection::{Access, Store};

const BUDGET: Duration = Duration::from_secs(10);
const LONG_BUDGET: Duration = Duration::from_secs(30);
const IDLE: Duration = Duration::from_secs(60);
const MAX_SHARED_FILES: usize = 1_024;
const MEMORY: &str = ":memory:";

pub type DataDir = Arc<dyn Fn(&str) -> PathBuf + Send + Sync>;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Place {
    owner: String,
    path: PathBuf,
    access: Access,
}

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
    files: HashMap<Place, (u64, Weak<File>)>,
    watchers: HashMap<u64, (u64, Arc<Out<Changed>>)>,
    releases: HashMap<String, u64>,
}

impl Table {
    fn room(&self, owner: &str) -> Result<()> {
        let held = self.handles.values().filter(|held| held.owner == owner);
        if held.count() >= MAX_OPEN {
            return Err(Error::busy(format!(
                "a plugin can hold {MAX_OPEN} databases open"
            )));
        }
        Ok(())
    }

    fn released(&self, owner: &str) -> u64 {
        self.releases.get(owner).copied().unwrap_or_default()
    }

    fn prune(&mut self) {
        self.files.retain(|_, (_, file)| file.strong_count() != 0);
    }

    fn room_for_file(&mut self, place: &Place) -> Result<()> {
        self.prune();
        if self.files.len() >= MAX_SHARED_FILES && !self.files.contains_key(place) {
            return Err(Error::busy("too many database files are open"));
        }
        Ok(())
    }

    fn shared(&self, place: Option<&Place>) -> Option<(u64, Arc<File>)> {
        let (key, file) = self.files.get(place?)?;
        Some((*key, file.upgrade()?))
    }
}

type Turns = HashMap<Place, Weak<Mutex<()>>>;

struct Inner {
    data_dir: DataDir,
    trace: Tracer,
    table: Mutex<Table>,
    opening: Mutex<Turns>,
    next: AtomicU64,
}

#[derive(Clone)]
pub struct Db {
    inner: Arc<Inner>,
}

impl Db {
    pub fn new(data_dir: DataDir, trace: Tracer) -> Self {
        let inner = Inner {
            data_dir,
            trace,
            table: Mutex::default(),
            opening: Mutex::default(),
            next: AtomicU64::new(1),
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    pub fn open(&self, owner: &str, open: &Open) -> Result<Opened> {
        let released = self.inner.lock().released(owner);
        let place = self.resolve(owner, open)?;
        let turn = place.as_ref().map(|place| self.inner.turn(place));
        let _one_at_a_time = turn
            .as_ref()
            .map(|turn| turn.lock().unwrap_or_else(PoisonError::into_inner));
        let shared = {
            let mut table = self.inner.lock();
            table.room(owner)?;
            if let Some(place) = &place {
                table.room_for_file(place)?;
            }
            table.shared(place.as_ref())
        };
        let (key, file, set_aside) = match shared {
            Some((key, file)) => (key, file, None),
            None => {
                let key = self.inner.next.fetch_add(1, Ordering::SeqCst);
                let (file, set_aside) = self.start(key, place.as_ref(), open.reset_if_damaged)?;
                (key, Arc::new(file), set_aside)
            }
        };
        let mut table = self.inner.lock();
        table.room(owner)?;
        if table.released(owner) != released {
            return Err(Error::gone("the plugin went away"));
        }
        if let Some(place) = place {
            table.room_for_file(&place)?;
            table.files.insert(place, (key, Arc::downgrade(&file)));
        }
        let db = self.inner.next.fetch_add(1, Ordering::SeqCst);
        table.handles.insert(
            db,
            Handle {
                owner: owner.to_owned(),
                file,
                key,
            },
        );
        Ok(Opened::new(db).with_set_aside(set_aside.map(|path| to_slash(&path))))
    }

    pub fn close(&self, owner: &str, db: u64) -> Result<()> {
        let handle = {
            let mut table = self.inner.lock();
            self.inner.find(&table, owner, db)?;
            table.watchers.remove(&db);
            table.handles.remove(&db)
        };
        drop(handle);
        self.inner.lock().prune();
        Ok(())
    }

    pub fn release(&self, owner: &str) {
        let gone: Vec<Handle> = {
            let mut table = self.inner.lock();
            *table.releases.entry(owner.to_owned()).or_default() += 1;
            let ids: Vec<u64> = table
                .handles
                .iter()
                .filter(|(_, held)| held.owner == owner)
                .map(|(id, _)| *id)
                .collect();
            ids.iter()
                .filter_map(|id| {
                    table.watchers.remove(id);
                    table.handles.remove(id)
                })
                .collect()
        };
        drop(gone);
        self.inner.lock().prune();
    }

    pub fn changed(&self, owner: &str, db: u64, out: Out<Changed>) -> Flow {
        let inner = Arc::clone(&self.inner);
        let owner = owner.to_owned();
        hold(move || {
            let id = {
                let mut table = inner.lock();
                inner.find(&table, &owner, db)?;
                let id = inner.next.fetch_add(1, Ordering::SeqCst);
                table.watchers.insert(db, (id, Arc::new(out)));
                id
            };
            Ok(Subscription::new(move || {
                let mut table = inner.lock();
                if table.watchers.get(&db).is_some_and(|held| held.0 == id) {
                    table.watchers.remove(&db);
                }
            }))
        })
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
            let fresh = store.refresh();
            store.limit(budget, move || {
                watched
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_ref()
                    .is_none_or(oneshot::Sender::is_abandoned)
            });
            let result = fresh.and_then(|()| work(store));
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

    fn start(
        &self,
        key: u64,
        place: Option<&Place>,
        reset: bool,
    ) -> Result<(File, Option<PathBuf>)> {
        let path = place.map(|place| place.path.as_path());
        let access = place.map_or(Access::Own, |place| place.access);
        let read_only = access == Access::ReadOnly;
        if let Some(parent) = path.and_then(Path::parent).filter(|_| !read_only) {
            create(parent)?;
        }
        let mut set_aside = None;
        let mut store = match connection::open(path, access) {
            Err(error) if reset && !read_only && error.code == app_system_base::Code::Damaged => {
                let Some(path) = path else { return Err(error) };
                set_aside = Some(connection::set_aside(path)?);
                connection::open(Some(path), access)?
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
                while let Ok(mut job) = queue.recv() {
                    loop {
                        job(&mut store, &tell);
                        let Ok(next) = queue.recv_timeout(IDLE) else {
                            break;
                        };
                        job = next;
                    }
                    store.rest();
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

    fn resolve(&self, owner: &str, open: &Open) -> Result<Option<Place>> {
        if open.path == MEMORY {
            return Ok(None);
        }
        if open.path.is_empty() {
            return Err(Error::invalid("a database needs a path"));
        }
        let place = |path: PathBuf, access: Access| {
            let access = if open.read_only {
                Access::ReadOnly
            } else {
                access
            };
            Ok(Some(Place {
                owner: owner.to_owned(),
                path,
                access,
            }))
        };
        let mut wanted = from_slash(&open.path);
        let root = (self.inner.data_dir)(owner);
        create(&root)?;
        if wanted.is_absolute() {
            let path = real_place(&wanted);
            let inner = files::real(&root)
                .ok()
                .and_then(|root| Some(path.strip_prefix(root).ok()?.to_owned()));
            let Some(inner) = inner else {
                let touch = if open.read_only {
                    Touch::Read
                } else {
                    Touch::Write
                };
                record_file(&self.inner.trace, owner, touch, &to_slash(&path));
                return place(path, Access::Outside);
            };
            wanted = inner;
        }
        let path = files::within(&root, &wanted)?;
        for side in opened::SIDES {
            let mut name = wanted.clone().into_os_string();
            name.push(side);
            files::within(&root, Path::new(&name))?;
        }
        place(path, Access::Own)
    }
}

fn real_place(path: &Path) -> PathBuf {
    let beside = || {
        let folder = files::real(path.parent()?).ok()?;
        Some(folder.join(path.file_name()?))
    };
    files::real(path)
        .ok()
        .or_else(beside)
        .unwrap_or_else(|| path.to_owned())
}

fn create(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder)
        .map_err(|error| Error::failed(format!("{}: {error}", folder.display())))
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, Table> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn turn(&self, place: &Place) -> Arc<Mutex<()>> {
        let mut opening = self.opening.lock().unwrap_or_else(PoisonError::into_inner);
        opening.retain(|_, turn| turn.strong_count() > 0);
        if let Some(turn) = opening.get(place).and_then(Weak::upgrade) {
            return turn;
        }
        let turn = Arc::default();
        opening.insert(place.clone(), Arc::downgrade(&turn));
        turn
    }

    fn find<'a>(&self, table: &'a Table, owner: &str, db: u64) -> Result<&'a Handle> {
        table
            .handles
            .get(&db)
            .filter(|handle| handle.owner == owner)
            .ok_or_else(|| Error::not_found(format!("database {db} is not open")))
    }

    fn tell(&self, key: u64, changes: &[TableChange]) {
        let listeners: Vec<(u64, Arc<Out<Changed>>)> = {
            let table = self.lock();
            table
                .handles
                .iter()
                .filter(|(_, handle)| handle.key == key)
                .filter_map(|(db, _)| Some((*db, Arc::clone(&table.watchers.get(db)?.1))))
                .collect()
        };
        for (db, out) in listeners {
            let changed = Changed::new(db, changes.to_vec());
            let _ = out.send(&changed);
        }
    }
}

#[cfg(test)]
mod tests;

mod info;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod start;
mod tidy;
#[cfg(windows)]
mod win;

use std::{
    any::Any,
    collections::BTreeMap,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use app_system_base::{
    Error, Result,
    contract::Out,
    flow::{Flow, hold},
    path::{from_slash, to_slash},
    subscription::Subscription,
    trace::{Tracer, What, record},
};
use fuyu_system_desktop::apps::Installed;

pub use tidy::Found;
use tidy::{extension_of, tidy};

const STORE: &str = r"shell:AppsFolder\";
const MAX_PATH_BYTES: usize = 8192;
const MAX_FILES: usize = 64;
const MAX_FILES_BYTES: usize = 16 * 1024;
const PROGRAMS: &[&str] = if cfg!(windows) {
    &["lnk", "url", "exe", "appref-ms"]
} else {
    &["app"]
};
const PACE: Pace = Pace {
    quiet: Duration::from_secs(2),
    longest: Duration::from_secs(30),
    shows: Duration::from_secs(4),
    look: Duration::from_millis(100),
};

pub type Ring = Arc<dyn Fn() + Send + Sync>;

pub trait Shelf: Send + Sync + 'static {
    fn found(&self) -> Result<Vec<Found>>;
    fn order(&self, name: &str) -> Vec<u8>;
    fn launch(&self, target: &Target, files: &[PathBuf]) -> Result<()>;
    fn seek(&self, target: &Target) -> Result<Seen>;
    fn raise(&self, window: u64) -> Result<()>;
    fn watch(&self, ring: Ring) -> Box<dyn Any>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    App(String),
    File(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    Window(u64),
    Hidden,
    Gone,
}

#[derive(Clone, Copy)]
struct Pace {
    quiet: Duration,
    longest: Duration,
    shows: Duration,
    look: Duration,
}

#[derive(PartialEq)]
enum Heard {
    Touched,
    Stop,
}

#[derive(Default)]
struct Hub {
    next: u64,
    outs: BTreeMap<u64, Arc<Out<()>>>,
    thread: Option<Sender<Heard>>,
}

pub struct Library {
    shelf: Arc<dyn Shelf>,
    trace: Tracer,
    pace: Pace,
    hub: Mutex<Hub>,
}

impl Library {
    pub fn new(shelf: Arc<dyn Shelf>, trace: Tracer) -> Self {
        Self {
            shelf,
            trace,
            pace: PACE,
            hub: Mutex::default(),
        }
    }

    pub fn installed(&self) -> Result<Vec<Installed>> {
        let found = self.shelf.found()?;
        Ok(tidy(found, |name| self.shelf.order(name)))
    }

    pub fn launch(&self, owner: &str, path: &str, files: &[String]) -> Result<()> {
        let target = parse(path)?;
        let files = documents(files)?;
        self.start(owner, &target, &files)
    }

    pub fn activate(&self, owner: &str, path: &str) -> Result<()> {
        let target = parse(path)?;
        match self.shelf.seek(&target)? {
            Seen::Window(window) => return self.shelf.raise(window),
            Seen::Gone => return Err(Error::gone("the program is not running")),
            Seen::Hidden => self.start(owner, &target, &[])?,
        }
        let until = Instant::now() + self.pace.shows;
        loop {
            if let Seen::Window(window) = self.shelf.seek(&target)? {
                return self.shelf.raise(window);
            }
            if Instant::now() >= until {
                return Err(Error::failed("the program did not show a window"));
            }
            thread::sleep(self.pace.look);
        }
    }

    fn start(&self, owner: &str, target: &Target, files: &[PathBuf]) -> Result<()> {
        self.shelf.launch(target, files)?;
        let name = match target {
            Target::App(id) => format!("{STORE}{id}"),
            Target::File(path) => to_slash(path),
        };
        record(&self.trace, owner, What::Program, name);
        Ok(())
    }

    pub fn watch_changed(self: &Arc<Self>, out: Out<()>) -> Flow {
        let library = Arc::clone(self);
        hold(move || {
            let id = library.join(out)?;
            Ok(Subscription::new(move || library.leave(id)))
        })
    }

    fn join(self: &Arc<Self>, out: Out<()>) -> Result<u64> {
        let mut hub = self.hub();
        if hub.thread.is_none() {
            let (give, take) = mpsc::channel();
            let (library, touch) = (Arc::clone(self), give.clone());
            thread::Builder::new()
                .name("fuyu-apps".into())
                .spawn(move || library.follow(touch, &take))
                .map_err(|error| Error::failed(error.to_string()))?;
            hub.thread = Some(give);
        }
        hub.next += 1;
        let id = hub.next;
        hub.outs.insert(id, Arc::new(out));
        Ok(id)
    }

    fn leave(&self, id: u64) {
        let mut hub = self.hub();
        hub.outs.remove(&id);
        if hub.outs.is_empty()
            && let Some(thread) = hub.thread.take()
        {
            let _ = thread.send(Heard::Stop);
        }
    }

    fn follow(&self, touch: Sender<Heard>, heard: &Receiver<Heard>) {
        let _watched = self.shelf.watch(Arc::new(move || {
            let _ = touch.send(Heard::Touched);
        }));
        let mut last = self.print();
        while heard.recv() == Ok(Heard::Touched) {
            if !self.settle(heard) {
                return;
            }
            let now = self.print();
            if now.is_none() || now == last {
                continue;
            }
            last = now;
            let outs: Vec<_> = self.hub().outs.values().cloned().collect();
            for out in outs {
                let _ = out.send(&());
            }
        }
    }

    fn settle(&self, heard: &Receiver<Heard>) -> bool {
        let end = Instant::now() + self.pace.longest;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            match heard.recv_timeout(self.pace.quiet.min(left)) {
                Ok(Heard::Touched) => {}
                Err(RecvTimeoutError::Timeout) => return true,
                Ok(Heard::Stop) | Err(RecvTimeoutError::Disconnected) => return false,
            }
        }
    }

    fn print(&self) -> Option<u64> {
        let installed = self.installed().ok()?;
        let mut print = DefaultHasher::new();
        installed.hash(&mut print);
        Some(print.finish())
    }

    fn hub(&self) -> MutexGuard<'_, Hub> {
        self.hub.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn parse(path: &str) -> Result<Target> {
    if path.is_empty() || path.len() > MAX_PATH_BYTES || path.chars().any(char::is_control) {
        return Err(Error::invalid("not the path of a program"));
    }
    if let Some(id) = store_id(path) {
        return Ok(Target::App(id.to_owned()));
    }
    let file = from_slash(path);
    let program = file.file_name().is_some_and(|name| {
        let name = name.to_string_lossy();
        extension_of(&name, PROGRAMS).is_some() && !(cfg!(windows) && name.contains(':'))
    });
    if !file.is_absolute() || !program {
        return Err(Error::invalid("not the full path of a program"));
    }
    if !file.exists() {
        return Err(Error::not_found(format!("{path} does not exist")));
    }
    Ok(Target::File(file))
}

fn documents(files: &[String]) -> Result<Vec<PathBuf>> {
    if files.len() > MAX_FILES || files.iter().map(String::len).sum::<usize>() > MAX_FILES_BYTES {
        return Err(Error::invalid("too many files to hand over at once"));
    }
    files
        .iter()
        .map(|path| {
            let file = from_slash(path);
            if path.chars().any(|letter| letter.is_control() || (cfg!(windows) && letter == '"'))
                || !file.is_absolute()
            {
                return Err(Error::invalid("not the full path of a file"));
            }
            if !file.exists() {
                return Err(Error::not_found("a file to open does not exist"));
            }
            Ok(file)
        })
        .collect()
}

fn store_id(path: &str) -> Option<&str> {
    let head = path.get(..STORE.len())?;
    let id = &path[STORE.len()..];
    let matches = cfg!(windows) && head.replace('/', r"\").eq_ignore_ascii_case(STORE);
    (matches && !id.is_empty()).then_some(id)
}

#[cfg(test)]
mod tests;

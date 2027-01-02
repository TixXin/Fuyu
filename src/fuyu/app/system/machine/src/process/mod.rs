mod keep;
mod pipes;
mod redact;
mod run;
mod service;
mod which;

#[cfg(windows)]
#[path = "win.rs"]
mod system;

#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod system;

use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Arc, Mutex, PoisonError, mpsc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use app_system_base::{
    Error, Result,
    contract::{BoxFuture, Failure, Out},
    flow::{Flow, hold},
    path::to_slash,
    poll::Poller,
    reply::in_background,
    subscription::Subscription,
    trace::{Tracer, What, record},
};
use fuyu_system_machine::process::{
    Entry, Exit, Follow, Info, Keep, Kept, Named, Output, Run, Said, Watch, WriteStdin,
};

pub use service::ProcessService;

const WATCH_POLL: Duration = Duration::from_millis(250);
const RUNS_AT_ONCE: usize = 16;
const ASK_SHELL_AGAIN: Duration = Duration::from_secs(60);

type Answer<'a, T> = BoxFuture<'a, std::result::Result<T, Failure>>;
type Env = BTreeMap<String, String>;
type Login = Arc<Mutex<Option<Told>>>;
type Stops = Arc<Active>;

#[derive(Default)]
struct Active {
    going: Mutex<HashMap<String, HashMap<String, Arc<AtomicBool>>>>,
}

impl Active {
    fn try_start(&self, owner: &str, key: String, stop: Arc<AtomicBool>) -> Result<()> {
        let mut all = self.going.lock().unwrap_or_else(PoisonError::into_inner);
        let held = all.entry(owner.to_owned()).or_default();
        if held.len() >= RUNS_AT_ONCE {
            return Err(Error::busy("too many programs are running"));
        }
        held.insert(key, stop);
        Ok(())
    }

    fn remove(&self, owner: &str, key: &str) {
        let mut all = self.going.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(held) = all.get_mut(owner) {
            held.remove(key);
            if held.is_empty() {
                all.remove(owner);
            }
        }
    }

    fn release(&self, owner: &str) -> Vec<Arc<AtomicBool>> {
        let mut all = self.going.lock().unwrap_or_else(PoisonError::into_inner);
        all.remove(owner)
            .map(|held| held.into_values().collect())
            .unwrap_or_default()
    }

    #[cfg(test)]
    fn count(&self, owner: &str) -> usize {
        self.going
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(owner)
            .map_or(0, HashMap::len)
    }

    #[cfg(test)]
    fn insert(&self, owner: &str, key: &str, stop: Arc<AtomicBool>) {
        self.going
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(owner.to_owned())
            .or_default()
            .insert(key.to_owned(), stop);
    }
}

enum Told {
    Known(Env),
    Refused(Error, Instant),
}

struct Going {
    all: Stops,
    owner: String,
    key: String,
    stop: Arc<AtomicBool>,
}

impl Drop for Going {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.all.remove(&self.owner, &self.key);
    }
}

pub struct Processes {
    tracer: Tracer,
    poller: Poller,
    going: Stops,
    next: AtomicU64,
    login: Login,
    residents: Arc<keep::Residents>,
}

impl Processes {
    pub fn new(tracer: Tracer, poller: Poller) -> Self {
        Self {
            tracer,
            poller,
            going: Arc::default(),
            next: AtomicU64::new(0),
            login: Login::default(),
            residents: Arc::default(),
        }
    }

    pub fn release(&self, plugin: &str) {
        for stop in self.going.release(plugin) {
            stop.store(true, Ordering::SeqCst);
        }
        self.residents.release(plugin);
    }

    pub fn keep(&self, plugin: &str, mut keep: Keep) -> Answer<'static, Kept> {
        let residents = Arc::clone(&self.residents);
        let tracer = Arc::clone(&self.tracer);
        let login = Arc::clone(&self.login);
        let owner = plugin.to_owned();
        let turn = residents.turn(plugin);
        in_background(move || {
            let input = keep.input.take();
            let search = || search(&login, path_of(&keep.env));
            residents.keep(&owner, turn, &keep, input, search, |program| {
                record(&tracer, &owner, What::Program, to_slash(program));
            })
        })
    }

    pub fn let_go(&self, plugin: &str, id: String) -> Answer<'static, bool> {
        let residents = Arc::clone(&self.residents);
        let owner = plugin.to_owned();
        let turn = residents.turn(plugin);
        in_background(move || residents.let_go(&owner, turn, &id))
    }

    pub fn write_stdin(&self, plugin: &str, request: WriteStdin) -> Answer<'static, ()> {
        let queued = self.residents.write_stdin(plugin, request);
        Box::pin(async move {
            let written = match queued {
                Ok(written) => written.await.unwrap_or_else(|| Err(keep::input_closed())),
                Err(error) => Err(error),
            };
            written.map_err(Into::into)
        })
    }

    pub fn close_stdin(&self, plugin: &str, id: String) -> Answer<'static, ()> {
        let closed = self.residents.close_stdin(plugin, id);
        Box::pin(std::future::ready(closed.map_err(Into::into)))
    }

    pub fn follow(&self, plugin: &str, follow: Follow, out: Out<Said>) -> Flow {
        self.residents.follow(plugin, &follow, out)
    }

    pub fn run(&self, plugin: &str, run: Run) -> Answer<'static, Output> {
        let deadline = run::deadline(&run);
        let stop = Arc::new(AtomicBool::new(false));
        let key = self.next.fetch_add(1, Ordering::SeqCst).to_string();
        if let Err(error) = self.going.try_start(plugin, key.clone(), Arc::clone(&stop)) {
            return Box::pin(std::future::ready(Err(error.into())));
        }
        let going = Going {
            all: Arc::clone(&self.going),
            owner: plugin.to_owned(),
            key,
            stop: Arc::clone(&stop),
        };
        let tracer = Arc::clone(&self.tracer);
        let login = Arc::clone(&self.login);
        let owner = plugin.to_owned();
        let work = in_background(move || {
            let (send, receive) = mpsc::sync_channel(1);
            let cancelled = Arc::clone(&stop);
            run::spawn("fuyu-run", move || {
                let work = || {
                    run::check(&stop, deadline)?;
                    let path = path_of(&run.env);
                    #[cfg(windows)]
                    let search = search(&login, path);
                    #[cfg(target_os = "macos")]
                    let search = timed_search(&login, path, &stop, deadline)?;
                    run::execute(&run, &search, &stop, deadline, |program| {
                        record(&tracer, &owner, What::Program, to_slash(program));
                    })
                };
                let _ = send.send(work());
            })?;
            let left = deadline.saturating_duration_since(Instant::now());
            let result = receive.recv_timeout(left);
            if Instant::now() >= deadline || matches!(result, Err(mpsc::RecvTimeoutError::Timeout)) {
                cancelled.store(true, Ordering::SeqCst);
                return Err(run::timeout());
            }
            result.unwrap_or_else(|_| Err(Error::failed("the program worker stopped")))
        });
        Box::pin(async move {
            let _going = going;
            work.await
        })
    }

    pub fn which(&self, name: String) -> Answer<'static, Option<String>> {
        let login = Arc::clone(&self.login);
        in_background(move || {
            let found = search(&login, None).find(&name, None);
            Ok(found.map(|path| to_slash(&path)))
        })
    }

    pub fn login_env(&self) -> Answer<'static, BTreeMap<String, String>> {
        let login = Arc::clone(&self.login);
        in_background(move || login_env(&login))
    }

    pub fn list(&self) -> Answer<'static, Vec<Entry>> {
        in_background(system::entries)
    }

    pub fn info(&self, pid: u32) -> Answer<'static, Info> {
        in_background(move || described(pid, &[]))
    }

    pub fn info_env(&self, plugin: &str, asked: Named) -> Answer<'static, Info> {
        let tracer = Arc::clone(&self.tracer);
        let owner = plugin.to_owned();
        in_background(move || {
            let info = described(asked.pid, &asked.env)?;
            if !asked.env.is_empty() {
                let detail = format!("env of {}: {}", info.name, asked.env.join(", "));
                record(&tracer, &owner, What::OtherSecret, detail);
            }
            Ok(info)
        })
    }

    pub fn watch_exit(&self, watch: Watch, out: Out<Exit>) -> Flow {
        let poller = self.poller.clone();
        hold(move || {
            let pid = watch.pid;
            let Some(process) = system::Alive::open(watch)? else {
                let _ = out.send(&Exit::new(pid).with_code(None));
                return Ok(Subscription::new(|| {}));
            };
            let check = move || match process.ended() {
                Some(code) => {
                    let _ = out.send(&Exit::new(pid).with_code(code));
                    None
                }
                None => Some(WATCH_POLL),
            };
            Ok(poller.add(Duration::ZERO, check))
        })
    }
}

fn described(pid: u32, names: &[String]) -> Result<Info> {
    let mut info = system::details(pid)?;
    info.env = redact::named(&info.env, names);
    info.args = redact::arguments(info.args);
    Ok(info)
}

fn path_of(env: &BTreeMap<String, String>) -> Option<&str> {
    env.iter()
        .find(|(name, _)| {
            if cfg!(windows) {
                name.eq_ignore_ascii_case("PATH")
            } else {
                name.as_str() == "PATH"
            }
        })
        .map(|(_, value)| value.as_str())
}

fn login_env(login: &Login) -> Result<Env> {
    told_by(login, Instant::now, system::login_env)
}

fn told_by(
    login: &Login,
    now: impl Fn() -> Instant,
    ask: impl FnOnce() -> Result<Env>,
) -> Result<Env> {
    let mut told = login.lock().unwrap_or_else(PoisonError::into_inner);
    cached(&mut told, now, ask, || true)
}

fn cached(
    told: &mut Option<Told>,
    now: impl Fn() -> Instant,
    ask: impl FnOnce() -> Result<Env>,
    remember: impl FnOnce() -> bool,
) -> Result<Env> {
    match told.as_ref() {
        Some(Told::Known(env)) => return Ok(env.clone()),
        Some(Told::Refused(error, at)) if now().duration_since(*at) < ASK_SHELL_AGAIN => {
            return Err(error.clone());
        }
        _ => {}
    }
    let answer = ask();
    if !remember() {
        return answer;
    }
    *told = Some(match &answer {
        Ok(env) => Told::Known(env.clone()),
        Err(error) => Told::Refused(error.clone(), now()),
    });
    answer
}

#[cfg(target_os = "macos")]
fn timed_search(
    login: &Login,
    path: Option<&str>,
    stop: &AtomicBool,
    deadline: Instant,
) -> Result<which::Search> {
    if let Some(path) = path {
        return Ok(system::search(Some(path), None));
    }
    let mut told = loop {
        run::check(stop, deadline)?;
        match login.try_lock() {
            Ok(told) => break told,
            Err(std::sync::TryLockError::Poisoned(error)) => break error.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    };
    let env = cached(
        &mut told,
        Instant::now,
        || system::login_until(stop, deadline),
        || run::check(stop, deadline).is_ok(),
    ).ok();
    drop(told);
    run::check(stop, deadline)?;
    Ok(system::search(None, env.as_ref().and_then(|env| env.get("PATH"))))
}

#[cfg(windows)]
fn search(_: &Login, path: Option<&str>) -> which::Search {
    system::search(path.map(|path| path.trim()).filter(|path| !path.is_empty()))
}

#[cfg(target_os = "macos")]
fn search(login: &Login, path: Option<&str>) -> which::Search {
    match path {
        Some(path) => system::search(Some(path), None),
        None => {
            let env = login_env(login).ok();
            system::search(None, env.as_ref().and_then(|env| env.get("PATH")))
        }
    }
}

#[cfg(windows)]
pub(crate) use system::path_of_process;

#[cfg(test)]
mod tests;

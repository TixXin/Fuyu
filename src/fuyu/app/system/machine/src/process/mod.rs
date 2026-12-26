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
    collections::BTreeMap,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use app_system_base::{
    Error, Result,
    contract::{BoxFuture, Failure, Out},
    flow::{Flow, hold},
    owned::Owned,
    path::to_slash,
    poll::Poller,
    reply::in_background,
    subscription::Subscription,
    trace::{Tracer, What, record},
};
use fuyu_system_machine::process::{
    Entry, Exit, Follow, Info, Keep, Kept, Named, Output, Run, Said, Watch,
};

pub use service::ProcessService;

const WATCH_POLL: Duration = Duration::from_millis(250);
const RUNS_AT_ONCE: usize = 16;
const ASK_SHELL_AGAIN: Duration = Duration::from_secs(60);

type Answer<'a, T> = BoxFuture<'a, std::result::Result<T, Failure>>;
type Env = BTreeMap<String, String>;
type Login = Arc<Mutex<Option<Told>>>;
type Stops = Arc<Owned<Arc<AtomicBool>>>;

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
        in_background(move || Ok(residents.let_go(&owner, &id)))
    }

    pub fn follow(&self, plugin: &str, follow: Follow, out: Out<Said>) -> Flow {
        self.residents.follow(plugin, &follow, out)
    }

    pub fn run(&self, plugin: &str, run: Run) -> Answer<'static, Output> {
        if self.going.count(plugin) >= RUNS_AT_ONCE {
            return Box::pin(std::future::ready(Err(Error::busy(
                "too many programs are running",
            )
            .into())));
        }
        let stop = Arc::new(AtomicBool::new(false));
        let going = Going {
            all: Arc::clone(&self.going),
            owner: plugin.to_owned(),
            key: self.next.fetch_add(1, Ordering::SeqCst).to_string(),
            stop: Arc::clone(&stop),
        };
        self.going
            .insert(&going.owner, &going.key, Arc::clone(&stop));
        let tracer = Arc::clone(&self.tracer);
        let login = Arc::clone(&self.login);
        let owner = plugin.to_owned();
        let work = in_background(move || {
            let search = search(&login, path_of(&run.env));
            run::execute(&run, &search, &stop, |program| {
                record(&tracer, &owner, What::Program, to_slash(program));
            })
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
                let _ = out.send(&Exit { pid, code: None });
                return Ok(Subscription::new(|| {}));
            };
            let check = move || match process.ended() {
                Some(code) if out.send(&Exit { pid, code }).is_ok() => None,
                _ => Some(WATCH_POLL),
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
    match told.as_ref() {
        Some(Told::Known(env)) => return Ok(env.clone()),
        Some(Told::Refused(error, at)) if now().duration_since(*at) < ASK_SHELL_AGAIN => {
            return Err(error.clone());
        }
        _ => {}
    }
    let answer = ask();
    *told = Some(match &answer {
        Ok(env) => Told::Known(env.clone()),
        Err(error) => Told::Refused(error.clone(), now()),
    });
    answer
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

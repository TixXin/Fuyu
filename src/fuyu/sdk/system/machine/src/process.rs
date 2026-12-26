//! `process/v1`: run programs and see which ones are running.
//!
//! Paths cross this contract with forward slashes.

use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "process/v1";

/// The time limit of a run that names none, in milliseconds.
pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;
/// The longest time limit a run can ask for, in milliseconds.
pub const MAX_TIMEOUT_MS: u64 = 600_000;
/// The bytes kept of each output stream when a run names no limit.
pub const DEFAULT_OUTPUT: u64 = 1024 * 1024;
/// The most bytes a run can ask to keep of each output stream.
pub const MAX_OUTPUT: u64 = 4 * 1024 * 1024;

/// A program to run to its end.
///
/// No shell is involved: the arguments reach the program as written. A name without a folder is
/// looked up as [`Process::which`] does, so `npx` finds `npx.cmd` on Windows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    /// A name or a full path.
    pub program: String,
    /// The arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// The folder to run in; Fuyu's own when empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Variables added to, or replacing, those of Fuyu.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Variables of Fuyu the program does not get. `env` is applied afterwards.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_remove: Vec<String>,
    /// Text written to the program's input, as UTF-8. The input is closed after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdin: Option<String>,
    /// The time limit; [`DEFAULT_TIMEOUT_MS`] when empty, at most [`MAX_TIMEOUT_MS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    /// The bytes kept of each output stream; [`DEFAULT_OUTPUT`] when empty, at most
    /// [`MAX_OUTPUT`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output: Option<u64>,
}

/// What a program that ran to its end left behind.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Output {
    /// The exit code; none when a signal ended it.
    pub code: Option<i32>,
    /// What it printed. Text that is not UTF-8 is read in the system's code page.
    pub stdout: String,
    /// What it printed to the error stream.
    pub stderr: String,
    /// Whether either stream was longer than the limit and was cut.
    pub truncated: bool,
}

/// A program to look up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Which {
    /// A file name, with or without `.exe`, `.cmd` and the like, or a path.
    pub name: String,
}

/// A running process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// Its number.
    pub pid: u32,
    /// The number of the process that started it, which may have ended since.
    pub parent: u32,
    /// The file name of its program.
    pub name: String,
}

/// One process to ask about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pid {
    /// Its number.
    pub pid: u32,
}

/// One process to ask about, together with some of its environment variables.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Named {
    /// Its number.
    pub pid: u32,
    /// The names of the variables wanted.
    #[serde(default)]
    pub env: Vec<String>,
}

/// What is known of one process. A part the system does not tell, for instance about a process of
/// another user, is empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    /// Its number.
    pub pid: u32,
    /// The number of the process that started it.
    pub parent: u32,
    /// The file name of its program.
    pub name: String,
    /// The full path of its program.
    pub path: Option<String>,
    /// Its arguments, the program itself first. Values that look like secrets, such as the one
    /// after `--token` or in `key=…`, are replaced with `***`.
    pub args: Vec<String>,
    /// The environment variables asked for with [`Process::info_env`]; empty from
    /// [`Process::info`].
    pub env: BTreeMap<String, String>,
    /// The terminal it is attached to, such as `/dev/ttys003`; always empty on Windows.
    pub tty: Option<String>,
    /// When it started, in the system's own count. Only good for telling two processes that had
    /// the same number apart.
    pub started: Option<u64>,
}

/// The process whose end is waited for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Watch {
    /// Its number.
    pub pid: u32,
    /// [`Info::started`] of the process meant. When given and the number now belongs to another
    /// process, the one meant has ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<u64>,
}

/// A watched process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Exit {
    /// Its number.
    pub pid: u32,
    /// Its exit code; none when the system does not tell, or it had ended before the watch.
    pub code: Option<i32>,
}

service! {
    /// Run programs and see which ones are running.
    pub trait Process as ProcessV1 = "process/v1" {
        /// Run a program to its end. Everything it started ends with the call, at the latest
        /// when the time is up; to open something that stays, use the shell integration. Fails
        /// with `not-found` when there is no such program or folder, `timeout` when the time is
        /// up and `busy` when too many runs are going.
        async fn run(Run) -> Output, within 3600;
        /// The full path a name stands for; none when there is no such program.
        async fn which(Which) -> Option<String>;
        /// The variables a terminal of the user has, on macOS; the ones this program was
        /// started with on Windows. Asking starts no program on Windows.
        async fn login_env(()) -> BTreeMap<String, String>;
        /// Every running process.
        async fn list(()) -> Vec<Entry>;
        /// One process. Fails with `not-found` when it is not running.
        async fn info(Pid) -> Info;
        /// [`Process::info`] with the named environment variables filled in. A name containing
        /// KEY, TOKEN, SECRET, PASSWORD or PASSWD is never given.
        async fn info_env(Named) -> Info;
        /// A process ended; sent once. A process that is not running counts as ended.
        event exit(Watch) -> Exit;
    }
}

/// A process service for plugin tests: it runs nothing and answers what the test put in.
#[derive(Default)]
pub struct FakeProcess {
    state: Mutex<FakeState>,
}

#[derive(Default)]
struct FakeState {
    outputs: BTreeMap<String, Output>,
    runs: Vec<Run>,
    running: BTreeMap<u32, Info>,
    login_env: Option<BTreeMap<String, String>>,
}

impl FakeProcess {
    /// What running this program answers from here on; `which` then finds it too.
    pub fn set_output(&self, program: impl Into<String>, output: Output) {
        self.lock().outputs.insert(program.into(), output);
    }

    /// The runs asked for so far.
    pub fn runs(&self) -> Vec<Run> {
        self.lock().runs.clone()
    }

    /// Add a running process.
    pub fn add_process(&self, info: Info) {
        self.lock().running.insert(info.pid, info);
    }

    /// What `login_env` answers from here on.
    pub fn set_login_env(&self, env: BTreeMap<String, String>) {
        self.lock().login_env = Some(env);
    }

    fn lock(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn answer<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

impl Process for FakeProcess {
    fn run(&self, _caller: Caller, request: Run) -> BoxFuture<'_, Result<Output, Failure>> {
        let mut state = self.lock();
        let output = state.outputs.get(&request.program).cloned();
        state.runs.push(request);
        answer(output.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "no such program")))
    }

    fn which(
        &self,
        _caller: Caller,
        request: Which,
    ) -> BoxFuture<'_, Result<Option<String>, Failure>> {
        let found = self.lock().outputs.contains_key(&request.name);
        answer(Ok(found.then_some(request.name)))
    }

    fn login_env(
        &self,
        _caller: Caller,
        _request: (),
    ) -> BoxFuture<'_, Result<BTreeMap<String, String>, Failure>> {
        let env = self.lock().login_env.clone();
        answer(env.ok_or_else(|| Failure::new(Failure::UNSUPPORTED, "only macOS has this")))
    }

    fn list(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Entry>, Failure>> {
        let entry = |info: &Info| Entry {
            pid: info.pid,
            parent: info.parent,
            name: info.name.clone(),
        };
        let entries: Vec<Entry> = self.lock().running.values().map(entry).collect();
        answer(Ok(entries))
    }

    fn info(&self, _caller: Caller, request: Pid) -> BoxFuture<'_, Result<Info, Failure>> {
        let info = self.lock().running.get(&request.pid).cloned().map(|mut info| {
            info.env.clear();
            info
        });
        answer(info.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "not running")))
    }

    fn info_env(&self, _caller: Caller, request: Named) -> BoxFuture<'_, Result<Info, Failure>> {
        let info = self.lock().running.get(&request.pid).cloned().map(|mut info| {
            info.env.retain(|name, _| {
                let upper = name.to_ascii_uppercase();
                let secret = ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD"]
                    .iter()
                    .any(|mark| upper.contains(mark));
                !secret && request.env.iter().any(|wanted| wanted == name)
            });
            info
        });
        answer(info.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "not running")))
    }
}

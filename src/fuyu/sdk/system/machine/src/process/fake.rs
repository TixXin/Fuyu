use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure};
use fuyu_system_base::Bytes;

use super::{
    Ended, Entry, Follow, Info, Keep, Kept, KeptId, MAX_INPUT, Named, Output, Pid, Process, Run,
    Said, Which, WriteStdin,
};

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
    kept: Vec<(Kept, Keep)>,
    keeps: Vec<Keep>,
    let_go: Vec<String>,
    said: BTreeMap<u64, Vec<Said>>,
    stdin_open: BTreeMap<String, bool>,
    stdin_writes: BTreeMap<String, Vec<Bytes>>,
}

impl FakeProcess {
    /// The kept programs that were started so far, those that ended included.
    pub fn keeps(&self) -> Vec<Keep> {
        self.lock().keeps.clone()
    }

    /// The names [`Process::let_go`] was asked with so far.
    pub fn let_go_of(&self) -> Vec<String> {
        self.lock().let_go.clone()
    }

    /// The chunks written with [`Process::write_stdin`] to the latest start of `id`.
    pub fn stdin_writes(&self, id: &str) -> Vec<Bytes> {
        self.lock().stdin_writes.get(id).cloned().unwrap_or_default()
    }

    /// Whether the standard input of `id` is closed (or `id` is not running).
    pub fn stdin_closed(&self, id: &str) -> bool {
        !self.lock().stdin_open.get(id).copied().unwrap_or(false)
    }

    /// The kept program printed this; `lines` gives it. Send it with the fake host as well for
    /// a plugin that listens already.
    pub fn say(&self, run: u64, said: Said) {
        self.lock().said.entry(run).or_default().push(said);
    }

    /// The kept program ends on its own. Send the last [`Said`] with the fake host.
    pub fn end_kept(&self, id: &str, code: Option<i32>) {
        let mut state = self.lock();
        let found = state.kept.iter_mut().find(|(kept, _)| kept.id == id);
        if let Some((kept, _)) = found {
            kept.ended = Some(Ended { code, truncated: false });
        }
        state.stdin_open.insert(id.to_owned(), false);
    }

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

    fn keep(&self, _caller: Caller, request: Keep) -> BoxFuture<'_, Result<Kept, Failure>> {
        let mut state = self.lock();
        let without = Keep { input: None, ..request.clone() };
        let running = state
            .kept
            .iter()
            .find(|(kept, _)| kept.id == request.id && kept.ended.is_none())
            .cloned();
        if let Some((kept, keep)) = running {
            if request.input.is_some() {
                return answer(Err(Failure::new("busy", "that program still runs")));
            }
            if keep == without {
                return answer(Ok(kept));
            }
        }
        state.keeps.push(request.clone());
        let run = state.keeps.len() as u64;
        let kept = Kept {
            id: request.id.clone(),
            pid: 10_000 + run as u32,
            run,
            started_ms: 0,
            ended: None,
        };
        state.kept.retain(|(kept, _)| kept.id != request.id);
        state.stdin_open.insert(request.id.clone(), request.keep_stdin);
        state.stdin_writes.remove(&request.id);
        state.kept.push((kept.clone(), without));
        answer(Ok(kept))
    }

    fn kept(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Kept>, Failure>> {
        let kept: Vec<Kept> = self.lock().kept.iter().map(|(kept, _)| kept.clone()).collect();
        answer(Ok(kept))
    }

    fn let_go(&self, _caller: Caller, request: KeptId) -> BoxFuture<'_, Result<bool, Failure>> {
        let mut state = self.lock();
        let before = state.kept.len();
        state.kept.retain(|(kept, _)| kept.id != request.id);
        let found = state.kept.len() < before;
        state.stdin_open.remove(&request.id);
        state.let_go.push(request.id);
        answer(Ok(found))
    }

    fn write_stdin(
        &self,
        _caller: Caller,
        request: WriteStdin,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        if request.data.0.len() > MAX_INPUT {
            return answer(Err(Failure::new(Failure::BAD_PARAMS, "the input is too long")));
        }
        let mut state = self.lock();
        let found = state
            .kept
            .iter()
            .find(|(kept, _)| kept.id == request.id && request.run.is_none_or(|run| kept.run == run))
            .cloned();
        let Some((kept, keep)) = found else {
            return answer(Err(Failure::new(Failure::NOT_FOUND, "that program is not kept")));
        };
        if kept.ended.is_some() {
            return answer(Err(Failure::new("gone", "the program has ended")));
        }
        if !keep.keep_stdin {
            return answer(Err(Failure::new(
                Failure::BAD_PARAMS,
                "the program was not started with keepStdin",
            )));
        }
        if !state.stdin_open.get(&request.id).copied().unwrap_or(false) {
            return answer(Err(Failure::new("gone", "the program's input is closed")));
        }
        state.stdin_writes.entry(request.id).or_default().push(request.data);
        answer(Ok(()))
    }

    fn close_stdin(
        &self,
        _caller: Caller,
        request: KeptId,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        let mut state = self.lock();
        if !state.kept.iter().any(|(kept, _)| kept.id == request.id) {
            return answer(Err(Failure::new(Failure::NOT_FOUND, "that program is not kept")));
        }
        state.stdin_open.insert(request.id, false);
        answer(Ok(()))
    }

    fn lines(&self, _caller: Caller, request: Follow) -> BoxFuture<'_, Result<Vec<Said>, Failure>> {
        let state = self.lock();
        let is_kept = |(kept, _): &(Kept, Keep)| kept.id == request.id && kept.run == request.run;
        if !state.kept.iter().any(is_kept) {
            return answer(Err(Failure::new(Failure::NOT_FOUND, "that program is not kept")));
        }
        let mut lines = state.said.get(&request.run).cloned().unwrap_or_default();
        lines.retain(|said| said.seq > request.after);
        answer(Ok(lines))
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

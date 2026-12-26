use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Stdio},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use app_system_base::{
    Error, Result,
    contract::{Failure, Out},
    flow::Flow,
    oneshot,
    subscription::Subscription,
};
use fuyu_system_machine::process::{
    Ended, Follow, KEPT_LINES, Keep, Kept, MAX_INPUT, MAX_KEPT, MAX_LINE, MAX_LINES_A_SECOND, Said,
};

use super::{pipes::Pipes, run, system, which::Search};

const LONGEST_NAME: usize = 128;
const REMEMBERED_BYTES: usize = 256 * 1024;
const QUIET: Duration = Duration::from_secs(2);
const LONGEST_REST: Duration = Duration::from_secs(60);
#[cfg(unix)]
const TO_LEAVE: Duration = Duration::from_secs(2);
const TO_DIE: Duration = Duration::from_secs(5);
const SMALL_STACK: usize = 128 * 1024;

type Name = (String, String);

struct Ear {
    out: Out<Said>,
    _gone: oneshot::Sender<()>,
}

struct Told {
    kept: Kept,
    seq: u64,
    lines: VecDeque<Said>,
    bytes: usize,
    ears: HashMap<u64, Ear>,
    next_ear: u64,
}

struct Resident {
    keep: Keep,
    tree: system::Tree,
    told: Mutex<Told>,
    pace: Mutex<Pace>,
    ended: Condvar,
    let_go: AtomicBool,
}

#[derive(Default)]
pub(super) struct Residents {
    all: Mutex<HashMap<Name, Arc<Resident>>>,
    turns: Mutex<HashMap<String, u64>>,
    one_at_a_time: Mutex<()>,
    last_run: AtomicU64,
}

impl Residents {
    pub(super) fn turn(&self, plugin: &str) -> u64 {
        lock(&self.turns).get(plugin).copied().unwrap_or(0)
    }

    fn current(&self, plugin: &str, turn: u64) -> Result<MutexGuard<'_, HashMap<String, u64>>> {
        let turns = lock(&self.turns);
        if turns.get(plugin).copied().unwrap_or_default() != turn {
            return Err(Error::gone("the plugin was turned off"));
        }
        Ok(turns)
    }

    pub(super) fn keep(
        &self,
        plugin: &str,
        turn: u64,
        keep: &Keep,
        input: Option<String>,
        search: impl FnOnce() -> Search,
        starting: impl FnOnce(&PathBuf),
    ) -> Result<Kept> {
        if keep.id.is_empty() || keep.id.len() > LONGEST_NAME {
            return Err(Error::invalid("a kept program needs a name of at most 128 bytes"));
        }
        if input.as_ref().is_some_and(|text| text.len() > MAX_INPUT) {
            return Err(Error::invalid("the text for the input is too long"));
        }
        let _alone = lock(&self.one_at_a_time);
        let turns = self.current(plugin, turn)?;
        let name = (plugin.to_owned(), keep.id.clone());
        let before = lock(&self.all).get(&name).cloned();
        if let Some(before) = &before {
            let kept = lock(&before.told).kept.clone();
            if kept.ended.is_none() && input.is_some() {
                return Err(Error::busy("a program of that name still runs"));
            }
            if kept.ended.is_none() && before.keep == *keep {
                return Ok(kept);
            }
        } else if self.count(plugin) >= MAX_KEPT {
            return Err(Error::busy("the plugin keeps too many programs already"));
        }
        let previous = lock(&self.all).remove(&name);
        drop(turns);
        if let Some(previous) = previous {
            previous.end();
        }
        drop(self.current(plugin, turn)?);
        let what = run::Launch {
            program: &keep.program,
            args: &keep.args,
            cwd: keep.cwd.as_deref(),
            env: &keep.env,
            env_remove: &keep.env_remove,
        };
        let stdin = if input.is_some() { Stdio::piped() } else { Stdio::null() };
        let allowed = || self.current(plugin, turn).map(drop);
        let (mut child, tree) = run::launch(&what, &search(), stdin, starting, allowed)?;
        if let Some((text, pipe)) = input.zip(child.stdin.take())
            && let Err(error) = tell(text, pipe)
        {
            tree.kill();
            return Err(error);
        }
        let resident = Resident::start(keep.clone(), child, tree, self.next_run())?;
        let _turns = match self.current(plugin, turn) {
            Ok(turns) => turns,
            Err(error) => {
                resident.end();
                return Err(error);
            }
        };
        lock(&self.all).insert(name, Arc::clone(&resident));
        let kept = lock(&resident.told).kept.clone();
        Ok(kept)
    }

    pub(super) fn kept(&self, plugin: &str) -> Vec<Kept> {
        let all = lock(&self.all);
        let own = all.iter().filter(|((owner, _), _)| owner == plugin);
        let mut kept: Vec<Kept> =
            own.map(|(_, resident)| lock(&resident.told).kept.clone()).collect();
        kept.sort_by_key(|kept| kept.run);
        kept
    }

    pub(super) fn let_go(&self, plugin: &str, turn: u64, id: &str) -> Result<bool> {
        let _alone = lock(&self.one_at_a_time);
        let turns = self.current(plugin, turn)?;
        let removed = lock(&self.all).remove(&(plugin.to_owned(), id.to_owned()));
        drop(turns);
        if let Some(resident) = &removed {
            resident.end();
        }
        Ok(removed.is_some())
    }

    pub(super) fn release(&self, plugin: &str) {
        let mut turns = lock(&self.turns);
        *turns.entry(plugin.to_owned()).or_default() += 1;
        let released: Vec<Arc<Resident>> = lock(&self.all)
            .extract_if(|(owner, _), _| owner == plugin)
            .map(|(_, resident)| resident)
            .collect();
        drop(turns);
        for resident in released {
            let theirs = Arc::clone(&resident);
            if run::spawn("fuyu-kept-end", move || theirs.end()).is_err() {
                resident.tree.kill();
            }
        }
    }

    pub(super) fn follow(&self, plugin: &str, follow: &Follow, out: Out<Said>) -> Flow {
        let found = self.find(plugin, follow);
        let listening = found.map(|resident| resident.listen(follow.after, out));
        Box::pin(async move {
            if let Some((_listening, gone)) = listening {
                gone.await;
            }
            Err(Failure::from(gone()))
        })
    }

    pub(super) fn lines(&self, plugin: &str, follow: &Follow) -> Result<Vec<Said>> {
        let resident = self.find(plugin, follow).ok_or_else(gone)?;
        let told = lock(&resident.told);
        Ok(told.lines.iter().filter(|said| said.seq > follow.after).cloned().collect())
    }

    fn find(&self, plugin: &str, follow: &Follow) -> Option<Arc<Resident>> {
        let found = lock(&self.all).get(&(plugin.to_owned(), follow.id.clone())).cloned();
        found.filter(|resident| lock(&resident.told).kept.run == follow.run)
    }

    fn count(&self, plugin: &str) -> usize {
        lock(&self.all).keys().filter(|(owner, _)| owner == plugin).count()
    }

    fn next_run(&self) -> u64 {
        let next = now_ms().max(self.last_run.load(Ordering::SeqCst) + 1);
        self.last_run.store(next, Ordering::SeqCst);
        next
    }
}

impl Resident {
    fn start(keep: Keep, mut child: Child, tree: system::Tree, run: u64) -> Result<Arc<Self>> {
        let kept = Kept {
            id: keep.id.clone(),
            pid: child.id(),
            run,
            started_ms: now_ms(),
            ended: None,
        };
        let told = Told {
            kept,
            seq: 0,
            lines: VecDeque::new(),
            bytes: 0,
            ears: HashMap::new(),
            next_ear: 0,
        };
        let resident = Arc::new(Self {
            keep,
            tree,
            told: Mutex::new(told),
            pace: Mutex::default(),
            ended: Condvar::new(),
            let_go: AtomicBool::new(false),
        });
        let pipes = Pipes::default();
        let (printed, complained) = (child.stdout.take(), child.stderr.take());
        let theirs = Arc::clone(&resident);
        let started = theirs
            .hear(printed, false, &pipes)
            .and_then(|()| theirs.hear(complained, true, &pipes))
            .and_then(|()| {
                let theirs = Arc::clone(&resident);
                small("fuyu-kept", move || theirs.see_out(child, &pipes))
            });
        if let Err(error) = started {
            resident.tree.kill();
            return Err(error);
        }
        Ok(resident)
    }

    fn hear(
        self: &Arc<Self>,
        pipe: Option<impl Read + system::PipeHandle + Send + 'static>,
        error: bool,
        pipes: &Pipes,
    ) -> Result<()> {
        let Some(pipe) = pipe else { return Ok(()) };
        let mut pipe = pipes.add(pipe);
        let resident = Arc::clone(self);
        small("fuyu-kept-output", move || {
            let mut lines = Lines::default();
            let say = |pipe: &super::pipes::Pipe<_>, line| {
                while !pipe.stopped() {
                    let wait = lock(&resident.pace).take(Instant::now());
                    if wait.is_zero() {
                        resident.say(line, error);
                        return;
                    }
                    pipe.pause(wait);
                }
            };
            let mut piece = [0u8; 8 * 1024];
            while let Ok(read @ 1..) = pipe.next(&mut piece) {
                lines.take(&piece[..read], |line| say(&pipe, line));
            }
            lines.finish(|line| say(&pipe, line));
        })
    }

    fn see_out(&self, mut child: Child, pipes: &Pipes) {
        #[cfg(windows)]
        let status = child.wait();
        #[cfg(target_os = "macos")]
        let status = self.tree.wait(&mut child);
        let code = status.ok().and_then(|status| status.code());
        self.tree.kill();
        let longest = || if self.let_go.load(Ordering::SeqCst) { QUIET } else { LONGEST_REST };
        let is_whole = pipes.wait_until_empty(QUIET, longest);
        let ended = Ended { code, truncated: !is_whole };
        let mut told = lock(&self.told);
        told.say(Said { seq: 0, line: String::new(), error: false, ended: Some(ended) });
        told.kept.ended = Some(ended);
        drop(told);
        self.ended.notify_all();
    }

    fn say(&self, line: String, error: bool) {
        let mut told = lock(&self.told);
        if told.kept.ended.is_none() {
            told.say(Said { seq: 0, line, error, ended: None });
        }
    }

    fn listen(self: Arc<Self>, after: u64, out: Out<Said>) -> (Subscription, oneshot::Receiver<()>) {
        let (gone, left) = oneshot::channel();
        let mut told = lock(&self.told);
        for said in told.lines.iter().filter(|said| said.seq > after) {
            let _ = out.send(said);
        }
        told.next_ear += 1;
        let ear = told.next_ear;
        told.ears.insert(ear, Ear { out, _gone: gone });
        drop(told);
        let resident = self;
        let stop = move || {
            let ear = lock(&resident.told).ears.remove(&ear);
            drop(ear);
        };
        (Subscription::new(stop), left)
    }

    fn end(&self) {
        self.let_go.store(true, Ordering::SeqCst);
        #[cfg(unix)]
        {
            self.tree.ask();
            self.wait_for_end(TO_LEAVE);
        }
        self.tree.kill();
        self.wait_for_end(TO_DIE);
        let ears = std::mem::take(&mut lock(&self.told).ears);
        drop(ears);
    }

    fn wait_for_end(&self, patience: Duration) {
        let told = lock(&self.told);
        let running = |told: &mut Told| told.kept.ended.is_none();
        let waited = self.ended.wait_timeout_while(told, patience, running);
        drop(waited.unwrap_or_else(PoisonError::into_inner));
    }
}

impl Told {
    fn say(&mut self, mut said: Said) {
        self.seq += 1;
        said.seq = self.seq;
        for ear in self.ears.values() {
            let _ = ear.out.send(&said);
        }
        self.bytes += said.line.len();
        self.lines.push_back(said);
        while self.lines.len() > KEPT_LINES || self.bytes > REMEMBERED_BYTES {
            let Some(oldest) = self.lines.pop_front() else { break };
            self.bytes -= oldest.line.len();
        }
    }
}

#[derive(Default)]
pub(super) struct Lines {
    held: Vec<u8>,
    cut: bool,
}

impl Lines {
    pub(super) fn take(&mut self, bytes: &[u8], mut told: impl FnMut(String)) {
        for part in bytes.split_inclusive(|byte| *byte == b'\n') {
            let whole = part.ends_with(b"\n");
            let part = part.strip_suffix(b"\n").unwrap_or(part);
            let room = MAX_LINE.saturating_sub(self.held.len()).min(part.len());
            self.held.extend_from_slice(&part[..room]);
            self.cut |= room < part.len();
            if whole {
                told(self.line());
            }
        }
    }

    pub(super) fn finish(mut self, told: impl FnOnce(String)) {
        if !self.held.is_empty() {
            told(self.line());
        }
    }

    fn line(&mut self) -> String {
        let held = std::mem::take(&mut self.held);
        let cut = std::mem::take(&mut self.cut);
        let line = held.strip_suffix(b"\r").unwrap_or(&held);
        run::text(line, cut)
    }
}

#[derive(Default)]
struct Pace {
    sent: VecDeque<Instant>,
}

impl Pace {
    fn take(&mut self, now: Instant) -> Duration {
        const SECOND: Duration = Duration::from_secs(1);
        while self.sent.front().is_some_and(|at| now.duration_since(*at) >= SECOND) {
            self.sent.pop_front();
        }
        if self.sent.len() >= MAX_LINES_A_SECOND {
            return SECOND.saturating_sub(now.duration_since(self.sent[0]));
        }
        self.sent.push_back(now);
        Duration::ZERO
    }
}

fn tell(text: String, mut pipe: ChildStdin) -> Result<()> {
    small("fuyu-kept-input", move || {
        let _ = pipe.write_all(text.as_bytes());
    })
}

fn small(name: &str, work: impl FnOnce() + Send + 'static) -> Result<()> {
    thread::Builder::new()
        .name(name.into())
        .stack_size(SMALL_STACK)
        .spawn(work)
        .map(drop)
        .map_err(|error| Error::failed(error.to_string()))
}

fn gone() -> Error {
    Error::not_found("that program is not kept any more")
}

fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;

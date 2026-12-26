use std::{
    collections::BTreeMap,
    io::{ErrorKind, Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use app_system_base::{Error, Result, path::from_slash};
use fuyu_system_machine::process::{
    DEFAULT_OUTPUT, DEFAULT_TIMEOUT_MS, MAX_OUTPUT, MAX_TIMEOUT_MS, Output, Run,
};

use super::{pipes::Pipes, system, which::Search};

const SHORTEST_NAP: Duration = Duration::from_millis(1);
const LONGEST_NAP: Duration = Duration::from_millis(20);
const QUIET: Duration = Duration::from_secs(2);
const LONGEST_REST: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Kept {
    bytes: Vec<u8>,
    cut: bool,
}

type Stream = Arc<Mutex<Kept>>;

pub(super) struct Launch<'a> {
    pub(super) program: &'a str,
    pub(super) args: &'a [String],
    pub(super) cwd: Option<&'a str>,
    pub(super) env: &'a BTreeMap<String, String>,
    pub(super) env_remove: &'a [String],
}

pub(super) fn launch(
    what: &Launch<'_>,
    search: &Search,
    stdin: Stdio,
    starting: impl FnOnce(&PathBuf),
    allowed: impl Fn() -> Result<()>,
) -> Result<(Child, system::Tree)> {
    allowed()?;
    let folder = what.cwd.filter(|folder| !folder.is_empty());
    let folder = folder.map(from_slash);
    if let Some(folder) = &folder {
        if !folder.is_absolute() {
            return Err(Error::invalid("the folder must be a full path"));
        }
        if !folder.is_dir() {
            return Err(Error::not_found("there is no such folder"));
        }
    }
    let program = search
        .find(what.program, folder.as_deref())
        .ok_or_else(|| Error::not_found("there is no such program"))?;
    let mut command = Command::new(&program);
    command.args(what.args);
    if cfg!(unix) {
        command.env("PATH", &search.path);
    }
    for name in what.env_remove {
        command.env_remove(name);
    }
    command
        .envs(what.env)
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(folder) = &folder {
        command.current_dir(folder);
    }
    system::prepare(&mut command);
    allowed()?;
    starting(&program);
    allowed()?;
    let mut child = command.spawn().map_err(refused)?;
    #[cfg(windows)]
    let adopted = system::Tree::adopt(&child, &allowed);
    #[cfg(target_os = "macos")]
    let adopted = system::Tree::adopt(&child);
    match adopted {
        Ok(tree) => {
            if let Err(error) = allowed() {
                tree.kill();
                end(&mut child);
                return Err(error);
            }
            Ok((child, tree))
        }
        Err(error) => {
            end(&mut child);
            Err(error)
        }
    }
}

pub(super) fn deadline(run: &Run) -> Instant {
    let allowed = run.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
    Instant::now() + Duration::from_millis(allowed.min(MAX_TIMEOUT_MS))
}

pub(super) fn timeout() -> Error {
    Error::timeout("the program did not finish in time")
}

pub(super) fn check(stop: &AtomicBool, deadline: Instant) -> Result<()> {
    if Instant::now() >= deadline {
        Err(timeout())
    } else if stop.load(Ordering::SeqCst) {
        Err(Error::gone("the call was cancelled"))
    } else {
        Ok(())
    }
}

pub(super) fn execute(
    run: &Run,
    search: &Search,
    stop: &AtomicBool,
    deadline: Instant,
    starting: impl FnOnce(&PathBuf),
) -> Result<Output> {
    check(stop, deadline)?;
    let what = Launch {
        program: &run.program,
        args: &run.args,
        cwd: run.cwd.as_deref(),
        env: &run.env,
        env_remove: &run.env_remove,
    };
    let stdin = if run.stdin.is_some() { Stdio::piped() } else { Stdio::null() };
    let (mut child, tree) = launch(&what, search, stdin, starting, || check(stop, deadline))?;
    if let (Some(text), Some(mut input)) = (run.stdin.clone(), child.stdin.take()) {
        spawn("fuyu-run-input", move || {
            let _ = input.write_all(text.as_bytes());
        })?;
    }
    let limit = run.max_output.unwrap_or(DEFAULT_OUTPUT).min(MAX_OUTPUT);
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let pipes = Pipes::default();
    let printed = collect(child.stdout.take(), limit, &pipes)?;
    let complained = collect(child.stderr.take(), limit, &pipes)?;
    let mut nap = SHORTEST_NAP;
    let status = loop {
        if let Err(error) = check(stop, deadline) {
            tree.kill();
            end(&mut child);
            return Err(error);
        }
        #[cfg(target_os = "macos")]
        tree.track();
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => {
                tree.kill();
                end(&mut child);
                return Err(Error::failed(error.to_string()));
            }
        }
        thread::sleep(nap.min(deadline.saturating_duration_since(Instant::now())));
        nap = (nap * 2).min(LONGEST_NAP);
    };
    tree.kill();
    check(stop, deadline)?;
    let longest = LONGEST_REST.min(deadline.saturating_duration_since(Instant::now()));
    let is_whole = pipes.wait_until_empty(QUIET, || {
        if check(stop, deadline).is_ok() { longest } else { Duration::ZERO }
    });
    check(stop, deadline)?;
    let (stdout, out_cut) = read_back(&printed, is_whole);
    let (stderr, err_cut) = read_back(&complained, is_whole);
    check(stop, deadline)?;
    Ok(Output {
        code: status.code(),
        stdout,
        stderr,
        truncated: out_cut || err_cut,
    })
}

fn refused(error: std::io::Error) -> Error {
    match error.kind() {
        ErrorKind::NotFound => Error::not_found(error.to_string()),
        ErrorKind::InvalidInput => Error::invalid(error.to_string()),
        _ => Error::failed(error.to_string()),
    }
}

fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

pub(super) fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> Result<()> {
    thread::Builder::new()
        .name(name.into())
        .spawn(work)
        .map(drop)
        .map_err(|error| Error::failed(error.to_string()))
}

fn collect(
    pipe: Option<impl Read + system::PipeHandle + Send + 'static>,
    limit: usize,
    pipes: &Pipes,
) -> Result<Stream> {
    let stream = Stream::default();
    let theirs = Arc::clone(&stream);
    let pipe = pipe.map(|pipe| pipes.add(pipe));
    spawn("fuyu-run-output", move || {
        if let Some(mut pipe) = pipe {
            let mut piece = [0u8; 16 * 1024];
            while let Ok(read @ 1..) = pipe.next(&mut piece) {
                let mut kept = lock(&theirs);
                let room = limit.saturating_sub(kept.bytes.len()).min(read);
                kept.bytes.extend_from_slice(&piece[..room]);
                kept.cut |= room < read;
            }
        }
    })?;
    Ok(stream)
}

fn read_back(stream: &Stream, is_whole: bool) -> (String, bool) {
    let kept = std::mem::take(&mut *lock(stream));
    let cut = kept.cut || !is_whole;
    (text(&kept.bytes, cut), cut)
}

pub(super) fn text(bytes: &[u8], cut: bool) -> String {
    if let Some(wide) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units = wide.as_chunks::<2>().0.iter();
        let units = units.map(|pair| u16::from_le_bytes(*pair));
        return char::decode_utf16(units)
            .map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(error) if cut && error.error_len().is_none() => {
            String::from_utf8_lossy(&bytes[..error.valid_up_to()]).into_owned()
        }
        Err(_) => system::decode(bytes),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

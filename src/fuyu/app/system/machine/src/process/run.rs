use std::{
    collections::BTreeMap,
    io::{ErrorKind, Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use app_system_base::{Error, Result, path::from_slash};
use fuyu_system_machine::process::{
    DEFAULT_OUTPUT, DEFAULT_TIMEOUT_MS, MAX_OUTPUT, MAX_TIMEOUT_MS, Output, Run,
};

use super::{system, which::Search};

const SHORTEST_NAP: Duration = Duration::from_millis(1);
const LONGEST_NAP: Duration = Duration::from_millis(20);
const DRAIN: Duration = Duration::from_secs(2);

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
    starting: impl FnOnce(&PathBuf) -> Result<()>,
) -> Result<(Child, system::Tree)> {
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
    starting(&program)?;
    let mut child = command.spawn().map_err(refused)?;
    match system::Tree::adopt(&child) {
        Ok(tree) => Ok((child, tree)),
        Err(error) => {
            end(&mut child);
            Err(error)
        }
    }
}

pub(super) fn execute(
    run: &Run,
    search: &Search,
    stop: &AtomicBool,
    starting: impl FnOnce(&PathBuf),
) -> Result<Output> {
    let what = Launch {
        program: &run.program,
        args: &run.args,
        cwd: run.cwd.as_deref(),
        env: &run.env,
        env_remove: &run.env_remove,
    };
    let stdin = if run.stdin.is_some() { Stdio::piped() } else { Stdio::null() };
    let (mut child, tree) = launch(&what, search, stdin, |program| {
        if stop.load(Ordering::SeqCst) {
            return Err(cancelled());
        }
        starting(program);
        Ok(())
    })?;
    if let (Some(text), Some(mut input)) = (run.stdin.clone(), child.stdin.take()) {
        spawn("fuyu-run-input", move || {
            let _ = input.write_all(text.as_bytes());
        })?;
    }
    let limit = run.max_output.unwrap_or(DEFAULT_OUTPUT).min(MAX_OUTPUT);
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let (done, drained) = mpsc::channel();
    let printed = collect(child.stdout.take(), limit, done.clone())?;
    let complained = collect(child.stderr.take(), limit, done)?;
    let allowed = run.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
    let deadline = Instant::now() + Duration::from_millis(allowed.min(MAX_TIMEOUT_MS));
    let mut nap = SHORTEST_NAP;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => {
                tree.kill();
                end(&mut child);
                return Err(Error::failed(error.to_string()));
            }
        }
        let given_up = if stop.load(Ordering::SeqCst) {
            Some(cancelled())
        } else if Instant::now() >= deadline {
            Some(Error::timeout("the program did not finish in time"))
        } else {
            None
        };
        if let Some(error) = given_up {
            tree.kill();
            end(&mut child);
            return Err(error);
        }
        thread::sleep(nap);
        nap = (nap * 2).min(LONGEST_NAP);
    };
    tree.kill();
    let until = Instant::now() + DRAIN;
    for _ in 0..2 {
        let left = until.saturating_duration_since(Instant::now());
        if drained.recv_timeout(left).is_err() {
            break;
        }
    }
    let (stdout, out_cut) = read_back(&printed);
    let (stderr, err_cut) = read_back(&complained);
    Ok(Output {
        code: status.code(),
        stdout,
        stderr,
        truncated: out_cut || err_cut,
    })
}

fn cancelled() -> Error {
    Error::gone("the call was cancelled")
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
    pipe: Option<impl Read + Send + 'static>,
    limit: usize,
    done: mpsc::Sender<()>,
) -> Result<Stream> {
    let stream = Stream::default();
    let theirs = Arc::clone(&stream);
    spawn("fuyu-run-output", move || {
        if let Some(mut pipe) = pipe {
            let mut piece = [0u8; 16 * 1024];
            loop {
                let read = match pipe.read(&mut piece) {
                    Ok(0) => break,
                    Ok(read) => read,
                    Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break,
                };
                let mut kept = lock(&theirs);
                let room = limit.saturating_sub(kept.bytes.len()).min(read);
                kept.bytes.extend_from_slice(&piece[..room]);
                kept.cut |= room < read;
            }
        }
        let _ = done.send(());
    })?;
    Ok(stream)
}

fn read_back(stream: &Stream) -> (String, bool) {
    let kept = std::mem::take(&mut *lock(stream));
    (text(&kept.bytes, kept.cut), kept.cut)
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

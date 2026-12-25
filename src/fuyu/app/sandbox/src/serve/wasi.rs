use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use wasmi::{Caller, Error, Extern, Linker, errors::LinkerError};

use super::{
    fence::{Fence, Wish},
    files,
    machine::State,
    os,
    places::ACCES,
    stop::Stop,
    tape::{Host, Tape},
    veil,
};

pub const MODULE: &str = "wasi_snapshot_preview1";
pub const OK: u32 = 0;
pub const BADF: u32 = 8;
pub const FAULT: u32 = 21;
pub const INVAL: u32 = 28;
pub const NOSYS: u32 = 52;
const RIGHTS: u64 = 0x1fff_ffff;
pub const LINE_LIMIT: usize = 8 << 10;
const LOG_LIMIT: usize = 256 << 10;
const LOG_LINES: usize = 1000;
const OPENED_LIMIT: usize = 10_000;
const IO_LIMIT: usize = 1 << 20;
const PIECES: u32 = 1024;
const PATH_LIMIT: u32 = 32 << 10;
const HANDLES: usize = 256;
const REFUSED: usize = 20;
const SLEEP_LIMIT: Duration = Duration::from_secs(5);
const OVERSLEPT: u32 = u32::MAX;

static BOOT: LazyLock<Instant> = LazyLock::new(Instant::now);

pub type Waiting = Arc<Mutex<Option<(&'static str, String, Instant)>>>;

pub fn during<T>(
    waiting: &Waiting,
    call: &'static str,
    what: String,
    work: impl FnOnce() -> T,
) -> T {
    *waiting.lock().unwrap_or_else(PoisonError::into_inner) = Some((call, what, Instant::now()));
    let done = work();
    *waiting.lock().unwrap_or_else(PoisonError::into_inner) = None;
    done
}

fn nanos(time: Duration) -> u64 {
    u64::try_from(time.as_nanos()).unwrap_or(u64::MAX)
}

fn wall_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, nanos)
}

fn steady_now() -> u64 {
    nanos(BOOT.elapsed()) + 1_000_000_000
}

fn clock(id: u32) -> Option<u64> {
    match id {
        0 => Some(wall_now()),
        1 => Some(steady_now()),
        _ => None,
    }
}

pub fn shown(path: &Path) -> String {
    let path = path.to_string_lossy();
    if cfg!(windows) {
        let path = match path.strip_prefix(r"\\?\UNC\") {
            Some(share) => format!(r"\\{share}"),
            None => path.trim_start_matches(r"\\?\").to_owned(),
        };
        path.replace('\\', "/")
    } else {
        path.into_owned()
    }
}

pub enum Handle {
    Input,
    Output(Output),
    Root,
    File { file: std::fs::File, append: bool },
    Dir(Box<files::Folder>),
}

pub struct Output {
    name: &'static str,
    line: Vec<u8>,
    ready: Vec<String>,
    taken: usize,
    lost: usize,
}

impl Output {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            line: Vec::new(),
            ready: Vec::new(),
            taken: 0,
            lost: 0,
        }
    }

    fn take_in(&mut self, bytes: &[u8]) {
        let (kept, lost) = bytes.split_at(bytes.len().min(LOG_LIMIT.saturating_sub(self.taken)));
        self.taken += kept.len();
        self.lost += lost.len();
        for part in kept
            .split_inclusive(|byte| *byte == b'\n')
            .flat_map(|piece| piece.chunks(LINE_LIMIT))
        {
            self.line.extend_from_slice(part);
            if !part.ends_with(b"\n") && self.line.len() < LINE_LIMIT {
                continue;
            }
            if self.ready.len() < LOG_LINES {
                self.ready.push(format!(
                    "{}: {}",
                    self.name,
                    String::from_utf8_lossy(&self.line).trim_end()
                ));
            } else {
                self.lost += self.line.len();
            }
            self.line.clear();
        }
    }

    fn take_out(&mut self) -> Vec<String> {
        if self.lost > 0 {
            self.ready.push(format!(
                "{}: dropped {} more bytes in this turn",
                self.name, self.lost
            ));
        }
        (self.taken, self.lost) = (0, 0);
        std::mem::take(&mut self.ready)
    }
}

pub struct Wasi {
    pub fence: Fence,
    refused: Vec<String>,
    pub handles: HashMap<u32, Handle>,
    pub next: u32,
    pub waiting: Waiting,
    pub stop: Arc<Stop>,
    pub tape: Tape,
    slept: Duration,
    overslept: Option<u64>,
    told: RefCell<HashSet<String>>,
    tell: Tell,
}

pub type Tell = Box<dyn Fn(String) + Send>;

impl Wasi {
    pub fn new(fence: Fence, waiting: Waiting, stop: Arc<Stop>, tape: Tape, tell: Tell) -> Self {
        let handles = HashMap::from([
            (0, Handle::Input),
            (1, Handle::Output(Output::new("stdout"))),
            (2, Handle::Output(Output::new("stderr"))),
            (3, Handle::Root),
        ]);
        Self {
            fence,
            refused: Vec::new(),
            handles,
            next: 4,
            waiting,
            stop,
            tape,
            slept: Duration::ZERO,
            overslept: None,
            told: RefCell::default(),
            tell,
        }
    }

    pub fn new_turn(&mut self) {
        self.slept = Duration::ZERO;
    }

    pub fn overslept(&mut self) -> Option<u64> {
        self.overslept.take()
    }

    pub fn full(&self) -> bool {
        self.handles.len() >= HANDLES
    }

    pub fn open(&mut self, handle: Handle) -> u32 {
        let fd = self.next;
        self.next += 1;
        self.handles.insert(fd, handle);
        fd
    }

    pub fn pass(&mut self, place: &Path, wish: Wish) -> Result<PathBuf, u32> {
        let passed = self.during("look at", place.display().to_string(), || {
            self.fence.pass(place, wish)
        });
        if let Err(code) = passed {
            self.refuse(code, &shown(place));
        }
        passed
    }

    pub fn refuse(&mut self, code: u32, path: &str) {
        if code == ACCES && self.refused.len() < REFUSED {
            self.refused.push(format!(
                "{path} is refused: links in the plugin's own folder are not followed out of it, and its folder and everything above it stay where they are"
            ));
        }
    }

    pub fn touches(&self, did: &str, place: &Path) {
        if self.fence.is_own(place) {
            return;
        }
        let touched = format!("{did} {}", shown(place));
        let mut told = self.told.borrow_mut();
        if told.len() >= OPENED_LIMIT {
            told.clear();
        }
        if told.insert(touched.clone()) {
            (self.tell)(touched);
        }
    }

    pub fn during<T>(&self, call: &'static str, what: String, work: impl FnOnce() -> T) -> T {
        during(&self.waiting, call, what, work)
    }

    pub fn take_lines(&mut self) -> Vec<String> {
        let printed: Vec<String> = [1, 2]
            .iter()
            .filter_map(|fd| match self.handles.get_mut(fd) {
                Some(Handle::Output(output)) => Some(output.take_out()),
                _ => None,
            })
            .flatten()
            .collect();
        std::mem::take(&mut self.refused)
            .into_iter()
            .chain(printed)
            .collect()
    }
}

#[derive(Clone, Copy)]
pub enum Keep {
    All,
    Length,
    Entries,
}

pub struct View<'a> {
    pub bytes: &'a mut [u8],
    pub wasi: &'a mut Wasi,
    touched: Option<Vec<(u32, u32, Keep)>>,
}

impl View<'_> {
    pub fn slice(&mut self, at: u32, length: u32, keep: Keep) -> Option<&mut [u8]> {
        let (from, to) = (at as usize, (at as usize).checked_add(length as usize)?);
        let slice = self.bytes.get_mut(from..to)?;
        if let Some(touched) = &mut self.touched {
            touched.push((at, length, keep));
        }
        Some(slice)
    }

    fn part(&self, at: u32, length: u32) -> Option<&[u8]> {
        let at = at as usize;
        self.bytes.get(at..at.checked_add(length as usize)?)
    }

    pub fn put32(&mut self, at: u32, value: u32) -> Option<()> {
        self.slice(at, 4, Keep::All)?
            .copy_from_slice(&value.to_le_bytes());
        Some(())
    }

    pub fn put64(&mut self, at: u32, value: u64) -> Option<()> {
        self.slice(at, 8, Keep::All)?
            .copy_from_slice(&value.to_le_bytes());
        Some(())
    }

    fn get32(&self, at: u32) -> Option<u32> {
        let at = at as usize;
        self.bytes
            .get(at..at.checked_add(4)?)?
            .try_into()
            .ok()
            .map(u32::from_le_bytes)
    }

    fn get64(&self, at: u32) -> Option<u64> {
        let at = at as usize;
        self.bytes
            .get(at..at.checked_add(8)?)?
            .try_into()
            .ok()
            .map(u64::from_le_bytes)
    }

    pub fn text(&self, at: u32, length: u32) -> Option<String> {
        let part = self.part(at, length).filter(|_| length <= PATH_LIMIT)?;
        String::from_utf8(part.to_vec()).ok()
    }

    fn pieces(&self, at: u32, count: u32) -> Option<Vec<(u32, u32)>> {
        (0..count)
            .map(|index| {
                let at = at.checked_add(index * 8)?;
                Some((self.get32(at)?, self.get32(at.checked_add(4)?)?))
            })
            .collect()
    }
}

pub fn with(
    caller: &mut Caller<'_, State>,
    work: impl FnOnce(&mut View<'_>) -> Option<u32>,
) -> Result<u32, Error> {
    through(caller, false, work)
}

fn through(
    caller: &mut Caller<'_, State>,
    live: bool,
    work: impl FnOnce(&mut View<'_>) -> Option<u32>,
) -> Result<u32, Error> {
    let Some(memory) = caller.get_export("memory").and_then(Extern::into_memory) else {
        return Ok(FAULT);
    };
    let (bytes, state): (&mut [u8], &mut State) = memory.data_and_store_mut(&mut *caller);
    let stop = Arc::clone(&state.wasi.stop);
    let halt = || {
        if stop.forced() {
            Err(Error::new("stopped"))
        } else {
            Ok(())
        }
    };
    halt()?;
    let wasi = &mut state.wasi;
    if wasi.tape.plays() && !live {
        return play(bytes, wasi);
    }
    let recording = wasi.tape.on() && !live;
    let mut view = View {
        bytes,
        wasi,
        touched: recording.then(Vec::new),
    };
    let code = work(&mut view).unwrap_or(FAULT);
    if let Some(ms) = view.wasi.overslept {
        if recording {
            let writes = vec![(0, ms.to_le_bytes().to_vec())];
            view.wasi.tape.host(&Host {
                code: OVERSLEPT,
                writes,
            });
        }
        return Err(Error::new("it overslept"));
    }
    if let Some(touched) = view.touched.take() {
        let written = |(at, length, keep)| {
            let mut part = view.part(at, length)?.to_vec();
            match keep {
                Keep::All => {}
                Keep::Length => veil::bytes(&mut part),
                Keep::Entries => veil::names(&mut part),
            }
            Some((at, part))
        };
        let writes = touched.into_iter().filter_map(written).collect();
        view.wasi.tape.host(&Host { code, writes });
    }
    halt()?;
    Ok(code)
}

fn play(bytes: &mut [u8], wasi: &mut Wasi) -> Result<u32, Error> {
    let lost = || Error::new("the replay went another way than the recording");
    let host = wasi.tape.next_host().ok_or_else(lost)?;
    if host.code == OVERSLEPT {
        let ms = host.writes.first().and_then(|(_, ms)| ms.first_chunk());
        wasi.overslept = ms.map(|ms| u64::from_le_bytes(*ms));
        return Err(lost());
    }
    for (at, written) in host.writes {
        let from = at as usize;
        let place = from
            .checked_add(written.len())
            .and_then(|to| bytes.get_mut(from..to));
        place.ok_or_else(lost)?.copy_from_slice(&written);
    }
    Ok(host.code)
}

fn prints(caller: &Caller<'_, State>, fd: u32) -> bool {
    let handle = caller.data().wasi.handles.get(&fd);
    matches!(handle, Some(Handle::Output(_)))
}

fn write(
    view: &mut View<'_>,
    fd: u32,
    iovs: u32,
    count: u32,
    at: Option<u64>,
    written: u32,
) -> Option<u32> {
    if count > PIECES {
        return Some(INVAL);
    }
    let mut all = Vec::new();
    for (from, length) in view.pieces(iovs, count)? {
        let part = view.part(from, length)?;
        let room = IO_LIMIT - all.len();
        all.extend_from_slice(&part[..part.len().min(room)]);
        if part.len() > room {
            break;
        }
    }
    let waiting = Arc::clone(&view.wasi.waiting);
    let result = match view.wasi.handles.get_mut(&fd) {
        Some(Handle::Output(output)) => {
            output.take_in(&all);
            Ok(all.len())
        }
        Some(Handle::File { file, append }) => {
            during(&waiting, "fd_write", String::new(), || match at {
                Some(at) => files::at_offset(file, at, |file| file.write(&all)),
                None if *append => file.seek(SeekFrom::End(0)).and_then(|_| file.write(&all)),
                None => file.write(&all),
            })
        }
        _ => return Some(BADF),
    };
    match result {
        Ok(size) => view.put32(written, size as u32).map(|()| OK),
        Err(error) => Some(files::errno(&error)),
    }
}

fn read(
    view: &mut View<'_>,
    fd: u32,
    iovs: u32,
    count: u32,
    at: Option<u64>,
    got: u32,
) -> Option<u32> {
    if count > PIECES {
        return Some(INVAL);
    }
    let pieces = view.pieces(iovs, count)?;
    let mut want = 0;
    for (to, length) in &pieces {
        want = IO_LIMIT.min(want + view.part(*to, *length)?.len());
    }
    let mut buffer = vec![0; want];
    let waiting = Arc::clone(&view.wasi.waiting);
    let result = match view.wasi.handles.get_mut(&fd) {
        Some(Handle::Input) => Ok(0),
        Some(Handle::File { file, .. }) => {
            during(&waiting, "fd_read", String::new(), || match at {
                Some(at) => files::at_offset(file, at, |file| file.read(&mut buffer)),
                None => file.read(&mut buffer),
            })
        }
        _ => return Some(BADF),
    };
    let size = match result {
        Ok(size) => size,
        Err(error) => return Some(files::errno(&error)),
    };
    let mut rest = &buffer[..size];
    for (to, length) in pieces {
        let (now, later) = rest.split_at(rest.len().min(length as usize));
        view.slice(to, now.len() as u32, Keep::Length)?
            .copy_from_slice(now);
        rest = later;
    }
    view.put32(got, size as u32)?;
    Some(OK)
}

fn poll(view: &mut View<'_>, input: u32, output: u32, count: u32, done: u32) -> Option<u32> {
    if count > PIECES {
        return Some(INVAL);
    }
    let mut soonest: Option<(u64, u64)> = None;
    for index in 0..count {
        let at = input.checked_add(index.checked_mul(48)?)?;
        view.part(at, 48)?;
        if view.part(at + 8, 1)?[0] != 0 {
            return Some(NOSYS);
        }
        let (user, clock, mut left) = (view.get64(at)?, view.get32(at + 16)?, view.get64(at + 24)?);
        if view.part(at + 40, 1)?[0] & 1 == 1 {
            let Some(now) = self::clock(clock) else {
                return Some(INVAL);
            };
            left = left.saturating_sub(now);
        }
        if soonest.is_none_or(|(_, least)| left < least) {
            soonest = Some((user, left));
        }
    }
    let Some((user, left)) = soonest else {
        return Some(INVAL);
    };
    let left = Duration::from_nanos(left);
    view.wasi.slept = view.wasi.slept.saturating_add(left);
    if view.wasi.slept > SLEEP_LIMIT {
        view.wasi.overslept = Some(view.wasi.slept.as_millis() as u64);
        return Some(OK);
    }
    view.wasi
        .during("poll_oneoff", String::new(), || view.wasi.stop.rest(left));
    view.slice(output, 32, Keep::All)?.fill(0);
    view.put64(output, user)?;
    view.put32(done, 1)?;
    Some(OK)
}

fn link_plain(linker: &mut Linker<State>) -> Result<(), LinkerError> {
    linker.func_wrap(
        MODULE,
        "clock_time_get",
        |mut caller: Caller<'_, State>, id: u32, _precision: u64, out: u32| {
            with(&mut caller, |view| {
                let Some(now) = clock(id) else {
                    return Some(INVAL);
                };
                view.put64(out, now)?;
                Some(OK)
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "clock_res_get",
        |mut caller: Caller<'_, State>, _id: u32, out: u32| {
            with(&mut caller, |view| {
                view.put64(out, 100)?;
                Some(OK)
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "random_get",
        |mut caller: Caller<'_, State>, at: u32, length: u32| {
            with(&mut caller, |view| {
                if length as usize > IO_LIMIT {
                    return Some(INVAL);
                }
                Some(if os::random(view.slice(at, length, Keep::Length)?) {
                    OK
                } else {
                    files::EIO
                })
            })
        },
    )?;
    for (sizes, list) in [
        ("args_sizes_get", "args_get"),
        ("environ_sizes_get", "environ_get"),
    ] {
        linker.func_wrap(
            MODULE,
            sizes,
            |mut caller: Caller<'_, State>, count: u32, bytes: u32| {
                with(&mut caller, |view| {
                    view.put32(count, 0)?;
                    view.put32(bytes, 0)?;
                    Some(OK)
                })
            },
        )?;
        linker.func_wrap(
            MODULE,
            list,
            |_caller: Caller<'_, State>, _table: u32, _bytes: u32| OK,
        )?;
    }
    linker.func_wrap(MODULE, "sched_yield", |_caller: Caller<'_, State>| OK)?;
    linker.func_wrap(
        MODULE,
        "proc_exit",
        |_caller: Caller<'_, State>, code: u32| -> Result<(), Error> {
            Err(Error::i32_exit(code as i32))
        },
    )?;
    linker.func_wrap(
        MODULE,
        "poll_oneoff",
        |mut caller: Caller<'_, State>, input: u32, output: u32, count: u32, done: u32| {
            with(&mut caller, |view| poll(view, input, output, count, done))
        },
    )?;
    Ok(())
}

fn link_streams(linker: &mut Linker<State>) -> Result<(), LinkerError> {
    linker.func_wrap(
        MODULE,
        "fd_write",
        |mut caller: Caller<'_, State>, fd: u32, iovs: u32, count: u32, written: u32| {
            let live = prints(&caller, fd);
            through(&mut caller, live, |view| {
                write(view, fd, iovs, count, None, written)
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_pwrite",
        |mut caller: Caller<'_, State>, fd: u32, iovs: u32, count: u32, at: u64, written: u32| {
            let live = prints(&caller, fd);
            through(&mut caller, live, |view| {
                write(view, fd, iovs, count, Some(at), written)
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_read",
        |mut caller: Caller<'_, State>, fd: u32, iovs: u32, count: u32, got: u32| {
            with(&mut caller, |view| read(view, fd, iovs, count, None, got))
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_pread",
        |mut caller: Caller<'_, State>, fd: u32, iovs: u32, count: u32, at: u64, got: u32| {
            with(&mut caller, |view| {
                read(view, fd, iovs, count, Some(at), got)
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_seek",
        |mut caller: Caller<'_, State>, fd: u32, offset: i64, whence: u32, out: u32| {
            with(&mut caller, |view| {
                let waiting = Arc::clone(&view.wasi.waiting);
                let Some(Handle::File { file, .. }) = view.wasi.handles.get_mut(&fd) else {
                    return Some(BADF);
                };
                let to = match whence {
                    0 => SeekFrom::Start(offset as u64),
                    1 => SeekFrom::Current(offset),
                    2 => SeekFrom::End(offset),
                    _ => return Some(INVAL),
                };
                match during(&waiting, "fd_seek", String::new(), || file.seek(to)) {
                    Ok(at) => view.put64(out, at).map(|()| OK),
                    Err(error) => Some(files::errno(&error)),
                }
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_tell",
        |mut caller: Caller<'_, State>, fd: u32, out: u32| {
            with(&mut caller, |view| {
                let Some(Handle::File { file, .. }) = view.wasi.handles.get_mut(&fd) else {
                    return Some(BADF);
                };
                match file.stream_position() {
                    Ok(at) => view.put64(out, at).map(|()| OK),
                    Err(error) => Some(files::errno(&error)),
                }
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_close",
        |mut caller: Caller<'_, State>, fd: u32| {
            with(&mut caller, |view| {
                let Some(handle) = view.wasi.handles.remove(&fd) else {
                    return Some(BADF);
                };
                view.wasi.during("fd_close", String::new(), || drop(handle));
                Some(OK)
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_fdstat_get",
        |mut caller: Caller<'_, State>, fd: u32, out: u32| {
            with(&mut caller, |view| {
                let (kind, append) = match view.wasi.handles.get(&fd) {
                    Some(Handle::Input | Handle::Output(_)) => (2, false),
                    Some(Handle::Root | Handle::Dir(_)) => (3, false),
                    Some(Handle::File { append, .. }) => (4, *append),
                    None => return Some(BADF),
                };
                view.slice(out, 24, Keep::All)?.fill(0);
                view.slice(out, 1, Keep::All)?[0] = kind;
                view.slice(out + 2, 1, Keep::All)?[0] = u8::from(append);
                view.put64(out + 8, RIGHTS)?;
                view.put64(out + 16, RIGHTS)?;
                Some(OK)
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_fdstat_set_flags",
        |mut caller: Caller<'_, State>, fd: u32, flags: u32| {
            with(&mut caller, |view| {
                let Some(Handle::File { append, .. }) = view.wasi.handles.get_mut(&fd) else {
                    return Some(BADF);
                };
                *append = flags & 1 == 1;
                Some(OK)
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_prestat_get",
        |mut caller: Caller<'_, State>, fd: u32, out: u32| {
            with(&mut caller, |view| {
                if !matches!(view.wasi.handles.get(&fd), Some(Handle::Root)) {
                    return Some(BADF);
                }
                view.put32(out, 0)?;
                view.put32(out + 4, 1)?;
                Some(OK)
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_prestat_dir_name",
        |mut caller: Caller<'_, State>, fd: u32, at: u32, length: u32| {
            with(&mut caller, |view| {
                if !matches!(view.wasi.handles.get(&fd), Some(Handle::Root)) || length < 1 {
                    return Some(BADF);
                }
                view.slice(at, 1, Keep::All)?[0] = b'/';
                Some(OK)
            })
        },
    )?;
    Ok(())
}

pub fn link(linker: &mut Linker<State>) -> Result<(), LinkerError> {
    LazyLock::force(&BOOT);
    link_plain(linker)?;
    link_streams(linker)?;
    files::link(linker)
}

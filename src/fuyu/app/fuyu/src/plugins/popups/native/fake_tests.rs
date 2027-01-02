use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, PipeReader, PipeWriter, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
};

use serde_json::Value;

type PipeSlot = Arc<Mutex<Option<PipeWriter>>>;

static FAKED: Mutex<Option<HashMap<PathBuf, Sender<Spawned>>>> = Mutex::new(None);

pub(in super::super) struct FakeProgram {
    path: PathBuf,
    spawned: Receiver<Spawned>,
}

impl FakeProgram {
    pub(in super::super) fn new(path: PathBuf) -> Self {
        let (send, spawned) = channel();
        let mut all = FAKED.lock().unwrap_or_else(PoisonError::into_inner);
        all.get_or_insert_with(HashMap::new).insert(path.clone(), send);
        Self { path, spawned }
    }

    pub(in super::super) fn path(&self) -> PathBuf {
        self.path.clone()
    }

    pub(in super::super) fn next(&self) -> Spawned {
        self.spawned.recv_timeout(std::time::Duration::from_secs(5)).expect("a page process")
    }
}

impl Drop for FakeProgram {
    fn drop(&mut self) {
        let mut all = FAKED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(map) = all.as_mut() {
            map.remove(&self.path);
        }
    }
}

pub(in super::super) struct Spawned {
    pub folder: PathBuf,
    pub plugin: String,
    input: BufReader<PipeReader>,
    output: PipeSlot,
    ended: Arc<AtomicBool>,
    exited: Arc<AtomicBool>,
}

impl Spawned {
    pub(in super::super) fn read_line(&mut self) -> Option<Value> {
        let mut line = String::new();
        let bytes = self.input.read_line(&mut line).ok()?;
        (bytes > 0).then(|| serde_json::from_str(&line).expect("valid json from host"))
    }

    pub(in super::super) fn say(&self, value: &Value) {
        let mut slot = self.output.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(out) = slot.as_mut() {
            _ = writeln!(out, "{value}");
            _ = out.flush();
        }
    }

    pub(in super::super) fn exit(&self) {
        self.exited.store(true, Ordering::Release);
        self.output.lock().unwrap_or_else(PoisonError::into_inner).take();
    }

    pub(in super::super) fn was_killed(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }
}

pub(super) struct FakeChild {
    output: PipeSlot,
    ended: Arc<AtomicBool>,
    exited: Arc<AtomicBool>,
}

pub(super) enum Running {
    System(super::super::system::Running),
    Fake(FakeChild),
}

impl Running {
    pub(super) fn is_over(&mut self) -> bool {
        match self {
            Self::System(child) => child.is_over(),
            Self::Fake(child) => child.exited.load(Ordering::Acquire),
        }
    }

    pub(super) fn end(&mut self) {
        match self {
            Self::System(child) => child.end(),
            Self::Fake(child) => {
                child.ended.store(true, Ordering::Release);
                child.exited.store(true, Ordering::Release);
                child.output.lock().unwrap_or_else(PoisonError::into_inner).take();
            }
        }
    }

    pub(super) fn lets_come_up(&self) {
        if let Self::System(child) = self {
            child.lets_come_up();
        }
    }
}

type Started = (Running, Box<dyn Write + Send>, Box<dyn Read + Send>);

pub(super) fn start(
    program: &Path,
    folder: &Path,
    plugin: &str,
) -> io::Result<Started> {
    let sender = {
        let all = FAKED.lock().unwrap_or_else(PoisonError::into_inner);
        all.as_ref().and_then(|map| map.get(program).cloned())
    };
    let Some(sender) = sender else {
        let (child, input, output) = super::super::system::start(program, folder, plugin)?;
        return Ok((Running::System(child), Box::new(input), Box::new(output)));
    };
    let (their_in, our_in) = io::pipe()?;
    let (our_out, their_out) = io::pipe()?;
    let output: PipeSlot = Arc::new(Mutex::new(Some(their_out)));
    let ended = Arc::new(AtomicBool::new(false));
    let exited = Arc::new(AtomicBool::new(false));
    let spawned = Spawned {
        folder: folder.to_path_buf(),
        plugin: plugin.to_owned(),
        input: BufReader::new(their_in),
        output: Arc::clone(&output),
        ended: Arc::clone(&ended),
        exited: Arc::clone(&exited),
    };
    sender.send(spawned).map_err(|_| io::Error::other("fake page receiver closed"))?;
    let child = FakeChild { output, ended, exited };
    Ok((Running::Fake(child), Box::new(our_in), Box::new(our_out)))
}

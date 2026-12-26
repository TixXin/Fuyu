use std::{
    io::{BufRead, BufReader},
    process::{Child, Stdio},
    result::Result as Answer,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use app_system_base::{Error, clock::wall_ms};
use fuyu_system_sound::media_session::Repeat;

use super::{
    super::{Act, Found, Hear, Players, Playing, Signal, Song, Trouble},
    Apple, Tools, child,
    front::Front,
};

pub(super) const COMMAND: Duration = Duration::from_millis(2_500);
const FIRST_WORD: Duration = Duration::from_secs(2);
const QUICK_END: Duration = Duration::from_secs(5);
const STOP_WAIT: Duration = Duration::from_secs(1);

pub(super) struct Adapter {
    id: u64,
    apple: Apple,
    front: Arc<Mutex<Front>>,
    child: Child,
    reader: Option<JoinHandle<()>>,
    ending: Arc<AtomicBool>,
}

impl Adapter {
    pub(super) fn open(apple: Apple, hear: Hear) -> Answer<Self, Trouble> {
        let failed = |apple: &Apple, message: String| {
            apple.failures.fetch_add(1, Ordering::SeqCst);
            Trouble::Lost(message)
        };
        let started = Instant::now();
        let mut command = apple.tools.stream();
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command
            .spawn()
            .map_err(|error| failed(&apple, error.to_string()))?;
        let output = child.stdout.take();
        let ending = Arc::new(AtomicBool::new(false));
        let id = apple.adapters.fetch_add(1, Ordering::SeqCst) + 1;
        let front = Arc::new(Mutex::new(Front::default()));
        *apple
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some((id, Arc::clone(&front)));
        let (tell, told) = mpsc::channel();
        let (theirs, state, ends) = (apple.clone(), Arc::clone(&front), Arc::clone(&ending));
        let reader = thread::Builder::new()
            .name("fuyu-media-adapter".into())
            .spawn(move || {
                let mut spoke = false;
                for line in output
                    .into_iter()
                    .flat_map(|out| BufReader::new(out).lines())
                {
                    let Ok(line) = line else { break };
                    let signal = {
                        let mut guard = lock(&state);
                        let next = || theirs.keys.fetch_add(1, Ordering::SeqCst) + 1;
                        guard.hear(&line, wall_ms(), next)
                    };
                    let Some(signal) = signal else { continue };
                    if spoke {
                        hear(signal);
                    } else {
                        spoke = true;
                        theirs.failures.store(0, Ordering::SeqCst);
                        let _ = tell.send(());
                        hear(Signal::Sessions);
                    }
                }
                if ends.load(Ordering::SeqCst) {
                    return;
                }
                if !spoke && started.elapsed() < QUICK_END {
                    theirs.failures.fetch_add(1, Ordering::SeqCst);
                }
                hear(Signal::Lost);
            });
        let mut adapter = Self {
            id,
            apple,
            front,
            child,
            reader: None,
            ending,
        };
        match reader {
            Ok(reader) => adapter.reader = Some(reader),
            Err(error) => return Err(Trouble::Lost(error.to_string())),
        }
        match told.recv_timeout(FIRST_WORD) {
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err(Trouble::Lost("the media adapter ended".into()))
            }
            Ok(()) | Err(mpsc::RecvTimeoutError::Timeout) => Ok(adapter),
        }
    }

    fn with<T>(&self, key: u64, read: impl FnOnce(&Front) -> T) -> Answer<T, Trouble> {
        let front = lock(&self.front);
        if front.key == key && front.is_there() {
            Ok(read(&front))
        } else {
            Err(Trouble::Refused(Error::not_found("the player is gone")))
        }
    }
}

impl Drop for Adapter {
    fn drop(&mut self) {
        self.ending.store(true, Ordering::SeqCst);
        drop(self.child.stdin.take());
        child::finish(&mut self.child, STOP_WAIT);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        let mut current = self
            .apple
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if current.as_ref().is_some_and(|(id, _)| *id == self.id) {
            *current = None;
        }
    }
}

impl Players for Adapter {
    fn list(&mut self) -> Answer<Vec<Found>, Trouble> {
        let front = lock(&self.front);
        Ok(front
            .is_there()
            .then(|| Found {
                key: front.key,
                app: front.app(),
                current: true,
            })
            .into_iter()
            .collect())
    }

    fn song(&mut self, key: u64) -> Answer<Song, Trouble> {
        self.with(key, Front::song)
    }

    fn playing(&mut self, key: u64) -> Answer<Playing, Trouble> {
        let (reports_playing, pid, app, bundle) = self.with(key, |front| {
            (
                front.reports_playing(),
                front.pid(),
                front.app(),
                front.bundle_id(),
            )
        })?;
        let force_playing =
            !reports_playing && self.apple.tools.is_sounding(pid, &app, &bundle);
        self.with(key, |front| front.playing(force_playing))
    }

    fn picture(&mut self, key: u64) -> Answer<Option<Vec<u8>>, Trouble> {
        self.with(key, Front::picture)
    }

    fn act(&mut self, key: u64, act: Act) -> Answer<bool, Trouble> {
        if !self.with(key, Front::is_known)? {
            return Ok(false);
        }
        send(self.apple.tools.as_ref(), act)
            .map(|()| true)
            .map_err(|message| Trouble::Refused(Error::failed(message)))
    }

    fn silent(&self) -> bool {
        let front = lock(&self.front);
        front.is_there() && !front.reports_playing()
    }
}

pub(super) fn send(tools: &dyn Tools, act: Act) -> Answer<(), String> {
    let (command, value) = match act {
        Act::PlayPause => ("send", 2),
        Act::Next => ("send", 4),
        Act::Previous => ("send", 5),
        Act::Seek(to) => ("seek", to.saturating_mul(1_000)),
        Act::Shuffle(on) => ("shuffle", if on { 3 } else { 1 }),
        Act::Repeat(Repeat::Off) => ("repeat", 1),
        Act::Repeat(Repeat::One) => ("repeat", 2),
        Act::Repeat(Repeat::All) => ("repeat", 3),
    };
    child::run(
        tools.adapter(&[command.to_owned(), value.to_string()]),
        COMMAND,
    )
    .map(drop)
}

fn lock(front: &Mutex<Front>) -> MutexGuard<'_, Front> {
    front.lock().unwrap_or_else(PoisonError::into_inner)
}

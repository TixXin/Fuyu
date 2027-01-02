use std::{
    fs::{self, OpenOptions},
    io::{self, BufRead, BufReader, Error, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime},
};

#[cfg(not(windows))]
use super::mac as os;
#[cfg(windows)]
use super::win as os;
use super::Event;
use crate::{frame::{BYE, Frame}, lane::Note};

const SCRIPT: &str = include_str!("host.mjs");
const QUIT: Duration = Duration::from_secs(2);

pub(super) fn executable(program: &Path) -> bool {
    program.is_file() && os::executable(program)
}

struct Script(PathBuf);

impl Script {
    fn clean_stale(root: &Path) {
        let Ok(entries) = fs::read_dir(root) else {
            return;
        };
        let current = std::process::id();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Some(rest) = name
                .strip_prefix("node-host-")
                .and_then(|part| part.strip_suffix(".mjs"))
            else {
                continue;
            };
            let Some(pid) = rest.split('-').next().and_then(|part| part.parse::<u32>().ok()) else {
                continue;
            };
            if pid != current && !os::pid_alive(pid) {
                drop(fs::remove_file(entry.path()));
            }
        }
    }

    fn write(root: &Path) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        Self::clean_stale(root);
        let pid = std::process::id();
        let start = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
        for index in 0..64 {
            let path = root.join(format!("node-host-{pid}-{}-{index}.mjs", start.as_nanos()));
            let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                other => other?,
            };
            let script = Self(path);
            file.write_all(SCRIPT.as_bytes())?;
            return Ok(script);
        }
        Err(Error::other("cannot create Node host script"))
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        drop(fs::remove_file(&self.0));
    }
}

pub(super) struct Process {
    child: Child,
    tree: Option<os::Tree>,
    _script: Script,
    down: mpsc::Sender<Frame>,
}

impl Process {
    pub(super) fn open(
        program: &Path,
        root: &Path,
        events: mpsc::Sender<Event>,
        note: Note,
    ) -> io::Result<Self> {
        let script = Script::write(root)?;
        let mut command = Command::new(program);
        #[cfg(windows)]
        let cwd = os::working_dir(root)?;
        #[cfg(not(windows))]
        let cwd = root;
        command
            .arg(&script.0)
            .current_dir(cwd)
            .env_remove("NODE_OPTIONS")
            .env_remove("NODE_PATH")
            .env_remove("NODE_CHANNEL_FD")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        os::prepare(&mut command);
        let (down, frames) = mpsc::channel::<Frame>();
        let mut process = Self {
            child: command.spawn()?,
            tree: None,
            _script: script,
            down,
        };
        process.tree = Some(os::Tree::adopt(&process.child)?);
        let child = &mut process.child;
        let (Some(mut input), Some(output), Some(errors)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(Error::other("missing Node pipes"));
        };
        let lost = events.clone();
        thread::Builder::new().name("node-down".into()).spawn(move || {
            for frame in frames {
                if frame.write(&mut input).is_err() {
                    drop(lost.send(Event::Lost));
                    break;
                }
                if frame.op == BYE {
                    break;
                }
            }
        })?;
        thread::Builder::new().name("node-up".into()).spawn(move || {
            let mut out = BufReader::new(output);
            while let Ok(frame) = Frame::read(&mut out) {
                if events.send(Event::Up(frame)).is_err() {
                    return;
                }
            }
            drop(events.send(Event::Lost));
        })?;
        thread::Builder::new().name("node-errors".into()).spawn(move || {
            for line in BufReader::new(errors).lines().map_while(Result::ok) {
                let mut line = app_kernel::redacted(&line, None);
                line.truncate(line.floor_char_boundary(2048));
                note(line);
            }
        })?;
        Ok(process)
    }

    pub(super) fn pid(&self) -> u32 {
        self.child.id()
    }

    pub(super) fn send(&self, frame: Frame) {
        drop(self.down.send(frame));
    }

    pub(super) fn gone(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    pub(super) fn bye(&mut self) {
        self.send(Frame::new(BYE, 0, Vec::new()));
        let by = Instant::now() + QUIT;
        while Instant::now() < by && !self.gone() {
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        drop(self.tree.take());
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

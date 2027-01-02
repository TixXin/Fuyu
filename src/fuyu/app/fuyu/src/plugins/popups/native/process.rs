use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc::{Receiver, SyncSender, sync_channel}},
    time::{Duration, Instant},
};

use fuyu_api::Json;
use fuyu_contracts_island::PAGE_MESSAGE_BYTES;
use futures::channel::mpsc;
use serde::Deserialize;
use serde_json::json;

#[cfg(test)]
#[path = "fake_tests.rs"]
pub(super) mod fake;

#[cfg(test)]
use fake::{Running, start};
#[cfg(not(test))]
use super::system::{Running, start};
use crate::page_program::{InUse, PageProgram};

const WAITING: usize = 64;
const LINE_BYTES: u64 = PAGE_MESSAGE_BYTES as u64 + 128;
pub(super) const LEAVES_WITHIN: Duration = Duration::from_secs(1);
const LOOK_AGAIN: Duration = Duration::from_millis(20);
const MOST_FILES: usize = 5_000;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Said {
    Hello { version: String, protocol: u32 },
    Ready(()),
    Send(Json),
    Frame([i32; 4]),
    Log(String),
    Closed(()),
    #[serde(skip)]
    Unfit,
    #[serde(skip)]
    Damaged,
}

#[derive(Default)]
enum Alive {
    #[default]
    Starting,
    Running { running: Running, _held: InUse },
    Left,
}

type Shared = Arc<Mutex<Alive>>;

fn lock(child: &Shared) -> MutexGuard<'_, Alive> {
    child.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) struct Process {
    lines: SyncSender<String>,
    child: Shared,
}

fn lets_come_up(child: &Shared) {
    if let Alive::Running { running, .. } = &*lock(child) {
        running.lets_come_up();
    }
}

fn is_plain(folder: &Path) -> io::Result<()> {
    let mut left = vec![folder.to_owned()];
    let mut seen = 0;
    while let Some(next) = left.pop() {
        let kind = next.symlink_metadata()?.file_type();
        seen += 1;
        if seen > MOST_FILES || !(kind.is_dir() || kind.is_file()) {
            return Err(io::Error::other(format!("the page's folder has a link or too much in it: {}", next.display())));
        }
        if kind.is_dir() {
            for entry in next.read_dir()? {
                left.push(entry?.path());
            }
        }
    }
    Ok(())
}

fn write(mut to: impl Write, lines: &Receiver<String>) {
    while let Ok(line) = lines.recv() {
        if writeln!(to, "{line}").is_err() {
            return;
        }
    }
}

fn read(from: impl Read, mut told: mpsc::Sender<Said>) -> io::Result<()> {
    let mut from = BufReader::new(from);
    let mut line = Vec::new();
    loop {
        line.clear();
        if (&mut from).take(LINE_BYTES).read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        if line.last() != Some(&b'\n') {
            return Err(io::Error::other("a line over 256 KB"));
        }
        let Ok(said) = serde_json::from_slice(&line) else {
            log::warn!("plugins: a page program said something unknown");
            continue;
        };
        let must_hear = matches!(said, Said::Send(_) | Said::Ready(()) | Said::Closed(()) | Said::Hello { .. });
        if let Err(error) = told.try_send(said) && !error.is_disconnected() {
            if !must_hear {
                log::warn!("plugins: a page speaks faster than it is heard");
            } else if futures::executor::block_on(futures::SinkExt::send(&mut told, error.into_inner())).is_err() {
                return Ok(());
            }
        }
    }
}

fn run(program: &PageProgram, path: &Path, folder: &Path, plugin: &str, lines: Receiver<String>, mut told: mpsc::Sender<Said>, shared: &Shared) -> io::Result<()> {
    if matches!(*lock(shared), Alive::Left) {
        return Ok(());
    }
    is_plain(folder).inspect_err(|_| _ = told.try_send(Said::Unfit))?;
    let held = program.take(path).inspect_err(|_| _ = told.try_send(Said::Damaged))?;
    if matches!(*lock(shared), Alive::Left) {
        return Ok(());
    }
    let (mut child, input, output) = start(path, folder, plugin)?;
    {
        let mut slot = lock(shared);
        if matches!(*slot, Alive::Left) {
            drop(slot);
            child.end();
            return Ok(());
        }
        child.lets_come_up();
        *slot = Alive::Running { running: child, _held: held };
    }
    std::thread::Builder::new().name("page-tell".into()).spawn(move || write(input, &lines))?;
    read(output, told)
}

fn end(child: &Shared, by: Instant) {
    loop {
        let mut held = lock(child);
        match &mut *held {
            Alive::Starting => {
                *held = Alive::Left;
                return;
            }
            Alive::Left => return,
            Alive::Running { running, .. } => {
                if running.is_over() {
                    *held = Alive::Left;
                    return;
                }
                if Instant::now() >= by {
                    log::info!("plugins: a page program did not leave and was ended");
                    running.end();
                    *held = Alive::Left;
                    return;
                }
            }
        }
        drop(held);
        std::thread::sleep(LOOK_AGAIN);
    }
}

impl Process {
    pub(super) fn start(program: PageProgram, path: PathBuf, folder: PathBuf, plugin: Arc<str>, first: String, told: mpsc::Sender<Said>) -> io::Result<Self> {
        let (lines, waiting) = sync_channel(WAITING);
        _ = lines.try_send(first);
        let child = Shared::default();
        let shared = Arc::clone(&child);
        std::thread::Builder::new().name("page-hear".into()).spawn(move || {
            if let Err(error) = run(&program, &path, &folder, &plugin, waiting, told, &shared) {
                log::warn!("plugins: a page program failed: {error}");
            }
            end(&shared, Instant::now() + LEAVES_WITHIN);
        })?;
        Ok(Self { lines, child })
    }

    pub(super) fn say(&self, what: &Json) -> bool {
        self.lines.try_send(what.to_string()).is_ok()
    }

    pub(super) fn come_up(&self) {
        lets_come_up(&self.child);
        self.say(&json!({ "front": null }));
    }

    pub(super) fn leave(self) -> impl Future<Output = ()> + Send + 'static {
        let Self { lines, child } = self;
        _ = lines.try_send(json!({ "quit": null }).to_string());
        drop(lines);
        async move { end(&child, Instant::now() + LEAVES_WITHIN) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(text: &[u8]) -> (io::Result<()>, Vec<Said>) {
        let (told, mut hears) = mpsc::channel(8);
        let result = read(text, told);
        (result, std::iter::from_fn(|| hears.try_recv().ok()).collect())
    }

    #[test]
    fn known_lines_are_heard_and_unknown_ones_skipped() {
        let (result, said) = heard(b"{\"hello\":{\"version\":\"1.0.0\",\"protocol\":1}}\n{\"ready\":null}\nnot json\n{\"open\":1}\n{\"frame\":[1,2,3,4]}\n{\"send\":{\"a\":1}}\n");
        assert!(result.is_ok());
        assert_eq!(said, [Said::Hello { version: "1.0.0".into(), protocol: 1 }, Said::Ready(()), Said::Frame([1, 2, 3, 4]), Said::Send(json!({ "a": 1 }))]);
    }

    #[test]
    fn a_folder_with_a_link_in_it_is_not_a_page() {
        let home = tempfile::tempdir().unwrap();
        let page = home.path().join("page");
        std::fs::create_dir_all(page.join("pictures")).unwrap();
        std::fs::write(page.join("main.js"), "").unwrap();
        assert!(is_plain(&page).is_ok());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(home.path(), page.join("pictures").join("out")).unwrap();
            assert!(is_plain(&page).is_err());
        }
        assert!(is_plain(&home.path().join("none")).is_err());
    }

    #[test]
    fn a_line_without_an_end_stops_the_page() {
        let (result, said) = heard(&vec![b'a'; LINE_BYTES as usize + 1]);
        assert!(result.is_err() && said.is_empty());
    }
}

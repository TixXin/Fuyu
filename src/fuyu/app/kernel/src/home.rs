use std::{
    io,
    path::{Path, PathBuf},
    sync::mpsc,
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime},
};

use serde::{Deserialize, Serialize};

use crate::files;

pub const POINTER: &str = "home-next.json";
pub const PREVIOUS_POINTER: &str = "home.json";
pub const PORTABLE: &str = "fuyu-portable.txt";
pub const LOCK: &str = "fuyu.lock";
pub const LOCAL_LOCK: &str = "fuyu-instance.lock";
const BESIDE: &str = "data";
const PROBE: &str = ".fuyu-write-test";
const REFRESH: Duration = Duration::from_secs(60);
const LOOK: Duration = Duration::from_secs(5);
const STALE: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Asked,
    Portable,
    Pointed,
    Usual,
    AppData,
}

#[derive(Debug, Clone, Copy)]
pub struct Search<'a> {
    pub asked: Option<&'a str>,
    pub beside: Option<&'a Path>,
    pub usual: Option<&'a Path>,
    pub app_data: &'a Path,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    pub path: PathBuf,
    pub source: Source,
    pub blocked: Option<PathBuf>,
}

fn writable(folder: &Path) -> bool {
    let probe = folder.join(PROBE);
    let wrote = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&probe, b""));
    let _ = std::fs::remove_file(&probe);
    wrote.is_ok()
}

fn pointed(file: &Path) -> Option<PathBuf> {
    #[derive(Deserialize)]
    struct Pointer {
        home: String,
    }
    let text = std::fs::read_to_string(file).ok()?;
    let pointer: Pointer = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    absolute(&pointer.home)
}

pub fn previous(app_data: &Path) -> Option<PathBuf> {
    match app_data.join(POINTER).symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => pointed(&app_data.join(PREVIOUS_POINTER)),
        _ => None,
    }
}

pub fn keep_previous(app_data: &Path, home: &Path) -> io::Result<()> {
    if previous(app_data).as_deref() == Some(home) {
        let note = serde_json::json!({ "home": home });
        files::write(&app_data.join(POINTER), &serde_json::to_vec(&note)?)?;
    }
    Ok(())
}

fn absolute(path: &str) -> Option<PathBuf> {
    Some(PathBuf::from(path.trim())).filter(|path| path.is_absolute())
}

impl Search<'_> {
    pub fn find(&self) -> Home {
        let beside = self
            .beside
            .filter(|folder| folder.is_absolute() && folder.join(PORTABLE).is_file())
            .map(|folder| folder.join(BESIDE));
        let mut blocked = None;
        let (path, source) = if let Some(path) = self.asked.and_then(absolute) {
            (path, Source::Asked)
        } else if let Some(path) = beside.filter(|path| {
            let ready = writable(path);
            if !ready {
                blocked = Some(path.clone());
            }
            ready
        }) {
            (path, Source::Portable)
        } else if let Some(path) = pointed(&self.app_data.join(POINTER)) {
            (path, Source::Pointed)
        } else if let Some(path) = self.usual {
            (path.to_owned(), Source::Usual)
        } else {
            (self.app_data.to_owned(), Source::AppData)
        };
        Home {
            path,
            source,
            blocked,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Lock {
    computer: String,
    pid: u32,
    at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    Free,
    By { computer: String },
    Unclear { computer: Option<String> },
}

pub fn this_computer() -> String {
    if cfg!(windows) {
        return std::env::var("COMPUTERNAME").unwrap_or_default();
    }
    let asked = std::process::Command::new("scutil")
        .args(["--get", "ComputerName"])
        .output();
    asked
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default()
}

type Sight = (Option<Vec<u8>>, Option<SystemTime>);

fn sight(path: &Path) -> io::Result<Sight> {
    let bytes = files::read(path)?;
    let changed = path.metadata().and_then(|meta| meta.modified()).ok();
    Ok((bytes, changed))
}

pub fn taken(home: &Path, computer: &str) -> Taken {
    judge(files::read(&home.join(LOCK)), computer, files::now_ms())
}

fn judge(read: io::Result<Option<Vec<u8>>>, computer: &str, now: u64) -> Taken {
    let bytes = match read {
        Ok(None) => return Taken::Free,
        Ok(Some(bytes)) if bytes.is_empty() => return Taken::Free,
        Ok(Some(bytes)) => bytes,
        Err(_) => return Taken::Unclear { computer: None },
    };
    let Ok(lock) = serde_json::from_slice::<Lock>(&bytes) else {
        return Taken::Unclear { computer: None };
    };
    if !computer.is_empty() && lock.computer.to_lowercase() == computer.to_lowercase() {
        return Taken::Free;
    }
    match now.checked_sub(lock.at) {
        None => Taken::Unclear {
            computer: Some(lock.computer),
        },
        Some(age) if u128::from(age) < STALE.as_millis() => Taken::By {
            computer: lock.computer,
        },
        Some(_) => Taken::Free,
    }
}

pub fn watch_until_clear(home: &Path) -> bool {
    watch(&home.join(LOCK), STALE, LOOK)
}

fn watch(path: &Path, whole: Duration, look: Duration) -> bool {
    let began = Instant::now();
    let Ok(first) = sight(path) else {
        return false;
    };
    while first.0.is_some() && began.elapsed() < whole {
        std::thread::sleep(look);
        match sight(path) {
            Ok((None, _)) => return true,
            Ok(now) if now == first => {}
            _ => return false,
        }
    }
    true
}

pub struct Held {
    path: PathBuf,
    computer: String,
    stop: Option<mpsc::Sender<()>>,
    refresh: Option<JoinHandle<()>>,
}

fn sign(path: &Path, computer: &str) -> io::Result<()> {
    let lock = Lock {
        computer: computer.to_owned(),
        pid: std::process::id(),
        at: files::now_ms(),
    };
    files::write(path, &serde_json::to_vec(&lock)?)
}

pub fn hold(home: &Path, computer: &str) -> io::Result<Held> {
    let (path, computer) = (home.join(LOCK), computer.to_owned());
    let (stop, stopped) = mpsc::channel::<()>();
    let (at, name) = (path.clone(), computer.clone());
    let refresh = std::thread::Builder::new()
        .name("home-lock".into())
        .spawn(move || {
            while stopped.recv_timeout(REFRESH) == Err(mpsc::RecvTimeoutError::Timeout) {
                let _ = sign(&at, &name);
            }
        })?;
    sign(&path, &computer)?;
    Ok(Held {
        path,
        computer,
        stop: Some(stop),
        refresh: Some(refresh),
    })
}

impl Drop for Held {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(refresh) = self.refresh.take() {
            let _ = refresh.join();
        }
        let lock = files::read(&self.path).ok().flatten();
        let lock = lock.and_then(|bytes| serde_json::from_slice::<Lock>(&bytes).ok());
        if lock.is_some_and(|lock| lock.pid == std::process::id() && lock.computer == self.computer)
        {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests;

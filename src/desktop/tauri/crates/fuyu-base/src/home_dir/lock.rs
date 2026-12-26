use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::OnceLock,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const LOCK_FILE: &str = "fuyu.lock";
const REFRESH: Duration = Duration::from_secs(60);
const STALE_MS: u64 = 3 * 60 * 1000;
const WATCH: Duration = Duration::from_millis(STALE_MS);
const WATCH_POLL: Duration = Duration::from_secs(2);

static HELD: OnceLock<PathBuf> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Lock {
    pub computer: String,
    pub pid: u32,
    pub at: u64,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0)
}

#[cfg(not(target_os = "macos"))]
pub fn this_computer() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_default()
}

#[cfg(target_os = "macos")]
pub fn this_computer() -> String {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        std::process::Command::new("scutil")
            .args(["--get", "ComputerName"])
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
            .unwrap_or_default()
    })
    .clone()
}

pub fn read(home: &Path) -> Option<Lock> {
    serde_json::from_str(&fs::read_to_string(home.join(LOCK_FILE)).ok()?).ok()
}

pub fn held_elsewhere(lock: Option<Lock>, computer: &str, now: u64) -> Option<Lock> {
    lock.filter(|lock| !lock.computer.eq_ignore_ascii_case(computer) && now.saturating_sub(lock.at) < STALE_MS)
}

fn held_here(lock: Option<Lock>, computer: &str, now: u64) -> Option<u32> {
    lock.filter(|lock| lock.computer.eq_ignore_ascii_case(computer) && now.saturating_sub(lock.at) < STALE_MS).map(|lock| lock.pid)
}

pub fn holder_here(home: &Path) -> Option<u32> {
    held_here(read(home), &this_computer(), now_ms())
}

fn write(path: &Path) {
    let lock = Lock { computer: this_computer(), pid: std::process::id(), at: now_ms() };
    if let Ok(text) = serde_json::to_string(&lock) {
        let _ = crate::fs_write::replace_file(path, text.as_bytes());
    }
}

pub fn conflict(home: &Path) -> Option<Lock> {
    let now = now_ms();
    let lock = held_elsewhere(read(home), &this_computer(), now)?;
    if lock.at <= now {
        return Some(lock);
    }
    still_refreshed(home, lock, WATCH, WATCH_POLL)
}

fn stamp(path: &Path) -> io::Result<(Vec<u8>, Option<SystemTime>)> {
    Ok((fs::read(path)?, fs::metadata(path)?.modified().ok()))
}

fn still_refreshed(home: &Path, lock: Lock, watch: Duration, poll: Duration) -> Option<Lock> {
    let path = home.join(LOCK_FILE);
    let mut first = None;
    let until = Instant::now() + watch;
    loop {
        let readable = match stamp(&path) {
            Ok(seen) if first.as_ref().is_some_and(|first| *first != seen) => {
                return Some(read(home).unwrap_or(lock)).filter(|lock| !lock.computer.eq_ignore_ascii_case(&this_computer()));
            }
            Ok(seen) => {
                first = Some(seen);
                true
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                thread::sleep(poll);
                return path.exists().then_some(lock);
            }
            Err(_) => false,
        };
        if Instant::now() >= until {
            return if readable { None } else { Some(lock) };
        }
        thread::sleep(poll);
    }
}

pub fn take(home: &Path) {
    let path = home.join(LOCK_FILE);
    write(&path);
    if HELD.set(path.clone()).is_err() {
        return;
    }
    let _ = thread::Builder::new().name("home-lock".into()).spawn(move || loop {
        thread::sleep(REFRESH);
        write(&path);
    });
}

pub fn release() {
    let Some(path) = HELD.get() else {
        return;
    };
    let ours = read(path.parent().unwrap_or(path))
        .is_some_and(|lock| lock.pid == std::process::id() && lock.computer.eq_ignore_ascii_case(&this_computer()));
    if ours {
        let _ = fs::remove_file(path);
    }
}

pub fn conflict_message(home: &Path, lock: &Lock) -> String {
    format!(
        "浮屿的家目录 {home} 正在被电脑「{computer}」上的浮屿使用。两台电脑同时用一个家目录会互相覆盖数据，所以这次不启动。\n请先在那台电脑上退出浮屿；那台电脑已经关机的话，等 3 分钟再启动。\n\nThe Fuyu home folder {home} is in use by Fuyu on \"{computer}\". Two computers using one home would overwrite each other's data, so Fuyu will not start. Quit Fuyu there first, or if that computer is off, start again in 3 minutes.",
        home = home.display(),
        computer = lock.computer,
    )
}

#[cfg(test)]
mod tests {
    use super::{held_elsewhere, held_here, Lock, STALE_MS};

    fn lock(computer: &str, at: u64) -> Option<Lock> {
        Some(Lock { computer: computer.into(), pid: 1, at })
    }

    #[test]
    fn a_fresh_lock_of_another_computer_blocks() {
        let now = 10_000_000;
        assert!(held_elsewhere(lock("LAPTOP", now - 1_000), "DESKTOP", now).is_some());
    }

    #[test]
    fn this_computer_a_stale_lock_or_no_lock_does_not_block() {
        let now = 10_000_000;
        assert!(held_elsewhere(lock("desktop", now), "DESKTOP", now).is_none());
        assert!(held_elsewhere(lock("LAPTOP", now - STALE_MS), "DESKTOP", now).is_none());
        assert!(held_elsewhere(None, "DESKTOP", now).is_none());
    }

    #[test]
    fn the_installed_island_is_running_here_only_while_its_lock_is_fresh() {
        let now = 10_000_000;
        assert_eq!(held_here(lock("desktop", now - 1_000), "DESKTOP", now), Some(1));
        assert_eq!(held_here(lock("DESKTOP", now - STALE_MS), "DESKTOP", now), None);
        assert_eq!(held_here(lock("LAPTOP", now), "DESKTOP", now), None);
        assert_eq!(held_here(None, "DESKTOP", now), None);
    }
}

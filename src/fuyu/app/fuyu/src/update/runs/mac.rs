use std::{
    ffi::{CString, OsString},
    io,
    os::unix::{
        ffi::OsStrExt,
        process::{CommandExt, ExitStatusExt},
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use app_market::update::{PENDING, PREVIOUS, Plan, Runs, Seen, Start, copy_tree};

const OPEN: &str = "/usr/bin/open";
const TAR: &str = "/usr/bin/tar";
const PLIST: &str = "/usr/libexec/PlistBuddy";
const FACTS: &str = "Contents/Info.plist";
const UNPACKED: &str = "unpacked";
const OURS: &str = "FUYU_NEXT_";
const LOOK_EVERY: Duration = Duration::from_millis(250);

#[cfg(test)]
#[path = "mac/tests.rs"]
mod tests;

pub struct Here;

struct Started {
    open: Child,
    was_seen: bool,
}

impl Start for Started {
    fn seen(&mut self, healthy: &Path, wait: Duration) -> Seen {
        self.was_seen = true;
        let until = Instant::now() + wait;
        loop {
            if healthy.is_file() {
                return Seen::Healthy;
            }
            let ended = self.open.try_wait();
            if !matches!(ended, Ok(None)) {
                let was_killed = ended.is_ok_and(|status| status.is_some_and(|status| status.signal().is_some()));
                return match Seen::once_ended(healthy) {
                    Seen::Gone if was_killed => Seen::Still,
                    seen => seen,
                };
            }
            if Instant::now() >= until {
                return Seen::Still;
            }
            std::thread::sleep(LOOK_EVERY);
        }
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        if self.was_seen {
            let _ = self.open.kill();
            let _ = self.open.wait();
        }
    }
}

fn unfit(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

fn ask(program: &str, args: &[&Path]) -> io::Result<String> {
    let done = Command::new(program).args(args).stdin(Stdio::null()).output()?;
    if !done.status.success() {
        return Err(io::Error::other(format!("{program}: {}", String::from_utf8_lossy(&done.stderr).trim())));
    }
    Ok(String::from_utf8_lossy(&done.stdout).trim().to_owned())
}

fn clear(path: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn identity(app: &Path) -> io::Result<String> {
    ask(PLIST, &[Path::new("-c"), Path::new("Print :CFBundleIdentifier"), &app.join(FACTS)])
}

fn unpacked(package: &Path, into: &Path) -> io::Result<PathBuf> {
    clear(into)?;
    std::fs::create_dir_all(into)?;
    ask(TAR, &[Path::new("-xzf"), package, Path::new("-C"), into])?;
    let mut apps = Vec::new();
    for entry in std::fs::read_dir(into)? {
        let entry = entry?;
        let is_app = entry.file_type()?.is_dir() && entry.path().extension().is_some_and(|kind| kind == "app");
        if is_app {
            apps.push(entry.path());
        } else if !entry.file_name().as_bytes().starts_with(b"._") {
            return Err(unfit("the package holds something besides an app"));
        }
    }
    match (apps.pop(), apps.is_empty()) {
        (Some(only), true) => Ok(only),
        _ => Err(unfit("the package does not hold one app")),
    }
}

fn beside(app: &Path) -> io::Result<PathBuf> {
    let (folder, name) = app.parent().zip(app.file_name()).ok_or_else(|| unfit("the app is nowhere"))?;
    let mut hidden = OsString::from(".");
    hidden.push(name);
    hidden.push(".new");
    Ok(folder.join(hidden))
}

fn trade(one: &Path, other: &Path) -> io::Result<()> {
    let path = |path: &Path| CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other);
    let (from, to) = (path(one)?, path(other)?);
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_SWAP) } == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if !matches!(error.raw_os_error(), Some(libc::ENOTSUP | libc::EINVAL)) {
        return Err(error);
    }
    let mut aside = other.as_os_str().to_owned();
    aside.push(".old");
    let aside = PathBuf::from(aside);
    clear(&aside)?;
    std::fs::rename(other, &aside)?;
    if let Err(error) = std::fs::rename(one, other) {
        std::fs::rename(&aside, other)?;
        return Err(error);
    }
    std::fs::rename(&aside, one)
}

fn put_in_place(staged: &Path, app: &Path) -> io::Result<()> {
    if app.exists() {
        trade(staged, app)?;
        if let Err(error) = clear(staged) {
            log::warn!("{} stays: {error}", staged.display());
        }
        return Ok(());
    }
    std::fs::rename(staged, app)
}

fn install(plan: &Plan) -> io::Result<()> {
    let room = plan.work.join(UNPACKED);
    let fresh = unpacked(&plan.installer, &room)?;
    if !fresh.join(&plan.program).is_file() {
        return Err(unfit("the app in the package has no program"));
    }
    if identity(&fresh)? != identity(&plan.install)? {
        return Err(unfit("the package holds another app"));
    }
    let staged = beside(&plan.install)?;
    clear(&staged)?;
    if std::fs::rename(&fresh, &staged).is_err() {
        copy_tree(&fresh, &staged)?;
    }
    let put = put_in_place(&staged, &plan.install);
    if put.is_err() {
        let _ = clear(&staged);
    }
    let _ = clear(&room);
    put
}

fn is_untouched(plan: &Plan, previous: &Path) -> bool {
    [plan.program.as_str(), FACTS].iter().all(|file| {
        let read = |app: &Path| std::fs::read(app.join(file)).ok();
        read(previous).is_some_and(|was| read(&plan.install) == Some(was))
    })
}

fn restore(plan: &Plan) -> io::Result<()> {
    let previous = plan.work.join(PREVIOUS);
    if !previous.join(&plan.program).is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "there is no old copy"));
    }
    if is_untouched(plan, &previous) {
        return Ok(());
    }
    let staged = beside(&plan.install)?;
    clear(&staged)?;
    copy_tree(&previous, &staged)?;
    put_in_place(&staged, &plan.install)
}

fn is_running(process: libc::pid_t) -> bool {
    let found = unsafe { libc::kill(process, 0) } == 0;
    found || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

impl Runs for Here {
    fn gone(&self, process: u32, wait: Duration) -> bool {
        let Some(process) = libc::pid_t::try_from(process).ok().filter(|process| *process > 0) else { return false };
        let until = Instant::now() + wait;
        while is_running(process) {
            if Instant::now() >= until {
                return false;
            }
            std::thread::sleep(LOOK_EVERY);
        }
        true
    }

    fn install(&self, plan: &Plan) -> io::Result<bool> {
        super::checkpoint(plan)?;
        let done = install(plan);
        if let Err(error) = &done {
            log::error!("the new version is not put in place: {error}");
        }
        done.map(|()| true)
    }

    fn restore(&self, plan: &Plan) -> io::Result<()> {
        restore(plan).inspect_err(|error| log::warn!("the old version is not back yet: {error}"))
    }

    fn start(&self, program: &Path) -> io::Result<Box<dyn Start>> {
        let app = program.ancestors().nth(3).ok_or_else(|| unfit("the program is in no app"))?;
        let mut open = Command::new(OPEN);
        open.args(["-W", "-n"]);
        for (name, value) in std::env::vars_os().filter(|(name, _)| name.as_bytes().starts_with(OURS.as_bytes())) {
            let mut told = name;
            told.push("=");
            told.push(value);
            open.arg("--env").arg(told);
        }
        open.arg(app).args(["--args", crate::start::WATCHED]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        Ok(Box::new(Started { open: open.spawn()?, was_seen: false }))
    }
}

pub fn hand_over(plan: &Plan) -> io::Result<()> {
    Command::new(plan.work.join(PREVIOUS).join(&plan.program))
        .arg(crate::start::FINISH_UPDATE)
        .arg(plan.work.join(PENDING))
        .current_dir(&plan.work)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map(drop)
}

pub fn must_be_replaced_by_hand(app: &Path) -> bool {
    let may_write = |path: &Path| {
        CString::new(path.as_os_str().as_bytes()).is_ok_and(|path| unsafe { libc::access(path.as_ptr(), libc::W_OK) } == 0)
    };
    !(app.parent().is_some_and(may_write) && may_write(app))
}

pub fn browse(address: &str) -> io::Result<()> {
    Command::new(OPEN).arg(address).stdin(Stdio::null()).spawn().map(drop)
}

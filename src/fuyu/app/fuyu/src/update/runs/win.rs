use std::{
    io,
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, Command},
    time::{Duration, Instant},
};

use app_market::update::{PENDING, PREVIOUS, Plan, Runs, Seen, Start};
use windows::Win32::{
    Foundation::{CloseHandle, WAIT_OBJECT_0},
    System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
};

const WATCHER: &str = "fuyu-update.exe";
const LOOK_EVERY: Duration = Duration::from_millis(250);

pub struct Here;

struct Started(Child);

impl Start for Started {
    fn seen(&mut self, healthy: &Path, wait: Duration) -> Seen {
        let until = Instant::now() + wait;
        loop {
            if healthy.is_file() {
                return Seen::Healthy;
            }
            if !matches!(self.0.try_wait(), Ok(None)) {
                return Seen::once_ended(healthy);
            }
            if Instant::now() >= until {
                return Seen::Still;
            }
            std::thread::sleep(LOOK_EVERY);
        }
    }
}

impl Runs for Here {
    fn gone(&self, process: u32, wait: Duration) -> bool {
        let Ok(handle) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, process) }) else { return true };
        let waited = unsafe { WaitForSingleObject(handle, u32::try_from(wait.as_millis()).unwrap_or(u32::MAX)) };
        let _ = unsafe { CloseHandle(handle) };
        waited == WAIT_OBJECT_0
    }

    fn install(&self, plan: &Plan) -> io::Result<bool> {
        super::checkpoint(plan)?;
        use app_migrate::package::{self, Package};
        let kind = package::of(&plan.install);
        let extension = plan.installer.extension().unwrap_or_default();
        let ended = match kind {
            Package::Msi if extension.eq_ignore_ascii_case("msi") => {
                let windows = std::env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?;
                Command::new(Path::new(&windows).join("System32/msiexec.exe"))
                    .arg("/i").arg(&plan.installer).args(["/passive", "/norestart"]).status()?
            }
            Package::Installer | Package::Unknown if extension.eq_ignore_ascii_case("exe") => {
                Command::new(&plan.installer)
                    .args(app_migrate::rollback::INSTALLER_ARGUMENTS.iter().filter(|word| **word != "/R"))
                    .raw_arg(format!("/D={}", plan.install.display()))
                    .status()?
            }
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        };
        log::info!("the installer ended with {ended}");
        Ok(ended.success())
    }

    fn start(&self, program: &Path) -> io::Result<Box<dyn Start>> {
        Ok(Box::new(Started(Command::new(program).arg(crate::start::WATCHED).spawn()?)))
    }
}

pub fn hand_over(plan: &Plan) -> io::Result<()> {
    let watcher = plan.work.join(WATCHER);
    let old = if plan.give_up { plan.work.join(PREVIOUS) } else { plan.install.clone() };
    std::fs::copy(old.join(&plan.program), &watcher)?;
    Command::new(watcher)
        .arg(crate::start::FINISH_UPDATE)
        .arg(plan.work.join(PENDING))
        .creation_flags((DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP).0)
        .spawn()
        .map(drop)
}

pub fn must_be_replaced_by_hand(folder: &Path) -> bool {
    app_migrate::package::of(folder) == app_migrate::package::Package::Portable
}

pub fn browse(address: &str) -> io::Result<()> {
    Command::new("explorer.exe").arg(address).spawn().map(drop)
}

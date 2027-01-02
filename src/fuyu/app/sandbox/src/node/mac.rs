use std::{
    io::{self, Error},
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::Path,
    process::{Child, Command, Stdio},
};

pub(super) fn executable(path: &Path) -> bool {
    path.metadata().is_ok_and(|info| info.permissions().mode() & 0o111 != 0)
}

pub(super) fn pid_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    if pid <= 0 {
        return false;
    }
    unsafe {
        libc::kill(pid, 0) == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
}

pub(super) fn prepare(command: &mut Command) {
    command.process_group(0);
}

pub(super) struct Tree {
    group: libc::pid_t,
    guardian: Child,
}

impl Tree {
    pub(super) fn adopt(child: &Child) -> io::Result<Self> {
        let group = libc::pid_t::try_from(child.id()).map_err(Error::other)?;
        let guardian = Command::new("/bin/sh")
            .args(["-c", &format!("read _ || kill -9 -{group}")])
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self { group, guardian })
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        unsafe { libc::killpg(self.group, libc::SIGKILL) };
        let pipe = self.guardian.stdin.take();
        drop(self.guardian.kill());
        drop(self.guardian.wait());
        drop(pipe);
    }
}

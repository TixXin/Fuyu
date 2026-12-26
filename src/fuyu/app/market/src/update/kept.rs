use std::{
    collections::BTreeSet,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};

use app_system_base::replace::reach_disk;

use super::{
    resume::watch_over,
    swap::{CLOSED, HEALTHY, PENDING, Plan, clear},
};
use crate::backup::files;

pub const PREVIOUS: &str = "previous";
pub const INSTALLED: &str = "files.txt";
const UNINSTALL: &str = "uninstall.exe";
const FOLDERS: [&str; 2] = ["bin", "bundled"];

fn own(line: &str) -> Option<PathBuf> {
    let path = Path::new(line.trim());
    let is_inside = path.components().all(|part| matches!(part, Component::Normal(_)));
    (is_inside && !path.as_os_str().is_empty()).then(|| path.components().collect())
}

fn listed(folder: &Path) -> Option<BTreeSet<PathBuf>> {
    let list = std::fs::read_to_string(folder.join(INSTALLED)).ok()?;
    Some(list.lines().filter_map(own).collect())
}

fn walk(folder: &Path, under: &Path, into: &mut BTreeSet<PathBuf>) -> io::Result<()> {
    for entry in std::fs::read_dir(folder.join(under))? {
        let entry = entry?;
        let (kind, path) = (entry.file_type()?, under.join(entry.file_name()));
        if kind.is_dir() {
            walk(folder, &path, into)?;
        } else if kind.is_file() {
            into.insert(path);
        }
    }
    Ok(())
}

fn ours(install: &Path, program: &str) -> io::Result<BTreeSet<PathBuf>> {
    let mut all = match listed(install) {
        Some(all) => all,
        None => {
            let mut all = BTreeSet::new();
            for folder in FOLDERS.map(Path::new).into_iter().filter(|folder| install.join(folder).is_dir()) {
                walk(install, folder, &mut all)?;
            }
            all
        }
    };
    all.extend([program, UNINSTALL, INSTALLED].map(PathBuf::from));
    Ok(all)
}

#[cfg(target_os = "macos")]
pub fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let done = std::process::Command::new("/usr/bin/ditto").arg(from).arg(to).output()?;
    if done.status.success() { Ok(()) } else { Err(io::Error::other(String::from_utf8_lossy(&done.stderr).trim().to_owned())) }
}

#[cfg(not(target_os = "macos"))]
fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let mut all = BTreeSet::new();
    walk(from, Path::new(""), &mut all)?;
    copy_each(from, to, &all)
}

fn copy_each(from: &Path, to: &Path, those: &BTreeSet<PathBuf>) -> io::Result<()> {
    files::folder(to)?;
    for path in those {
        let (from, to) = (from.join(path), to.join(path));
        if !from.is_file() {
            continue;
        }
        if let Some(folder) = to.parent() {
            files::folder(folder)?;
        }
        std::fs::copy(from, to)?;
    }
    Ok(())
}

pub(super) fn bytes(plan: &Plan) -> io::Result<u64> {
    let paths = if cfg!(target_os = "macos") {
        let mut all = BTreeSet::new();
        walk(&plan.install, Path::new(""), &mut all)?;
        all
    } else {
        ours(&plan.install, &plan.program)?
    };
    let mut size = 0u64;
    for name in paths {
        match std::fs::metadata(plan.install.join(&name)) {
            Ok(file) => size = size.saturating_add(file.len()),
            Err(error) if error.kind() == io::ErrorKind::NotFound && name != Path::new(&plan.program) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(size)
}

pub fn keep_previous(plan: &Plan) -> io::Result<()> {
    let previous = plan.work.join(PREVIOUS);
    if plan.work.starts_with(&plan.install) || plan.install.starts_with(&plan.work) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the program and its old copy are in each other"));
    }
    if !plan.install.join(&plan.program).is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "there is no program to keep"));
    }
    files::folder(&plan.work)?;
    let _watching = watch_over(&plan.work).map_err(io::Error::other)?;
    if files::is_there(&plan.work.join(PENDING))? {
        return Err(io::Error::other("another update is pending"));
    }
    clear(&previous)?;
    if cfg!(target_os = "macos") {
        copy_tree(&plan.install, &previous)?;
    } else {
        copy_each(&plan.install, &previous, &ours(&plan.install, &plan.program)?)?;
    }
    for left in [
        HEALTHY, CLOSED, super::resume::TRIES, super::resume::FORMAT, super::resume::SHORT,
        super::preflight::CHECKPOINT, super::resume::ASKED,
    ] {
        clear(&plan.work.join(left))?;
    }
    files::write(&plan.work.join(PENDING), plan)
}

pub fn cancel_handoff(plan: &Plan) -> io::Result<()> {
    let _watching = watch_over(&plan.work).map_err(io::Error::other)?;
    let path = plan.work.join(PENDING);
    if files::read::<Plan>(&path)?.as_ref() == Some(plan) {
        files::remove(&path)?;
    }
    Ok(())
}

fn take_back(install: &Path, path: &Path) -> io::Result<()> {
    let file = install.join(path);
    if !file.is_file() {
        return Ok(());
    }
    std::fs::remove_file(file)?;
    for folder in path.ancestors().skip(1).take_while(|folder| !folder.as_os_str().is_empty()) {
        if std::fs::remove_dir(install.join(folder)).is_err() {
            break;
        }
    }
    Ok(())
}

fn put_back(from: &Path, to: &Path) -> io::Result<()> {
    let was = std::fs::read(from)?;
    if std::fs::read(to).is_ok_and(|now| now == was) {
        return Ok(());
    }
    let folder = to.parent().ok_or(io::ErrorKind::InvalidInput)?;
    files::folder(folder)?;
    let mut staged = tempfile::NamedTempFile::new_in(folder)?;
    staged.write_all(&was)?;
    #[cfg(unix)]
    staged.as_file().set_permissions(std::fs::metadata(from)?.permissions())?;
    reach_disk(staged.as_file())?;
    if std::fs::read(staged.path())? != was {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the old file was not written whole"));
    }
    staged.persist(to).map_err(|error| error.error)?;
    files::settle(folder)
}

pub fn restore(plan: &Plan) -> io::Result<()> {
    let previous = plan.work.join(PREVIOUS);
    let program = Path::new(&plan.program);
    let is_program = |path: &Path| {
        path == program || cfg!(windows) && path.to_str().is_some_and(|name| name.eq_ignore_ascii_case(&plan.program))
    };
    if !previous.join(program).is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "there is no old copy"));
    }
    let mut failed = None;
    if let (Some(now), Some(was)) = (listed(&plan.install), listed(&previous)) {
        for added in now.difference(&was).filter(|path| !is_program(path)) {
            if let Err(error) = take_back(&plan.install, added) {
                failed.get_or_insert(error);
            }
        }
    }
    let mut kept = BTreeSet::new();
    walk(&previous, Path::new(""), &mut kept)?;
    let list = kept.take(Path::new(INSTALLED));
    for path in kept.iter().filter(|path| !is_program(path)) {
        if let Err(error) = put_back(&previous.join(path), &plan.install.join(path)) {
            failed.get_or_insert(error);
        }
    }
    if let Some(error) = failed {
        return Err(error);
    }
    if let Some(list) = list {
        put_back(&previous.join(&list), &plan.install.join(&list))?;
    }
    put_back(&previous.join(program), &plan.install.join(program))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unreadable_source_does_not_remove_the_installed_program() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("fuyu.exe");
        std::fs::write(&program, "working").unwrap();
        assert!(put_back(&folder.path().join("missing"), &program).is_err());
        assert_eq!(std::fs::read_to_string(&program).unwrap(), "working");
    }
}

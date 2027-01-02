use std::{
    fs::{self, File, TryLockError},
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use app_system_base::replace::reach_disk;
use serde::{Deserialize, Serialize};

use super::{Action, Answer, Failure, Inner, Kind, Package, Phase, Program, Reporter, download, extract, pins::executable};
use crate::{backup::files, held};

impl Kind {
    pub(crate) fn active(&self) -> String {
        format!("{}-active.json", self.hidden)
    }

    fn lock(&self) -> String {
        format!("{}.lock", self.hidden)
    }

    fn stage(&self) -> String {
        format!("{}-stage", self.hidden)
    }

    pub(crate) fn mark(&self) -> String {
        format!("{}-v4", self.hidden)
    }

    fn removing(&self) -> String {
        format!("{}-remove.json", self.hidden)
    }

    fn part(&self, sha256: &str) -> String {
        format!("{}-{sha256}.part", self.hidden)
    }
}

#[derive(Serialize, Deserialize)]
struct Selection {
    active: String,
    previous: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refused: Option<String>,
}

#[derive(Default)]
struct Cache {
    bytes: u64,
    parts: Vec<PathBuf>,
    programs: Vec<(PathBuf, String)>,
}

pub(super) fn inspect(path: &Path, directory: bool) -> Result<Option<u64>, Failure> {
    let info = match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        info => info?,
    };
    #[cfg(windows)]
    if super::win::reparse(&info) {
        return Err(Failure::BadPath);
    }
    if (directory && !info.is_dir()) || (!directory && !info.is_file()) {
        return Err(Failure::BadPath);
    }
    Ok(Some(info.len()))
}

fn directory(path: &Path) -> Result<bool, Failure> {
    Ok(inspect(path, true)?.is_some())
}

fn owned(kind: &Kind, folder: &Path) -> Result<(), Failure> {
    let marker = folder.join(kind.mark());
    if !matches!(inspect(&marker, false)?, Some(1..=256))
        || folder.file_name() != Some(std::ffi::OsStr::new(&fs::read_to_string(marker)?))
    {
        return Err(Failure::BadPath);
    }
    Ok(())
}

fn clear_stage(kind: &Kind, home: &Path) -> Result<(), Failure> {
    let stage = home.join(kind.stage());
    if directory(&stage)? {
        files::remove_folder(&stage)?;
    }
    Ok(())
}

pub(super) fn staging(kind: &Kind, home: &Path) -> Result<PathBuf, Failure> {
    let path = home.join(kind.stage());
    if !directory(&path)? {
        files::folder(&path)?;
    }
    Ok(path)
}

fn installed(home: &Path, package: &Package) -> Result<PathBuf, Failure> {
    let folder = home.join(package.folder());
    if !directory(&folder)? {
        return Err(Failure::Missing);
    }
    owned(package.kind, &folder)?;
    if !package.windows() {
        directory(&folder.join("bin"))?;
    }
    Ok(folder.join(package.executable()))
}

fn publish(home: &Path, package: &Package, archive: &Path, report: &Reporter) -> Result<(), Failure> {
    let stage = staging(package.kind, home)?.join("ready");
    let folder = home.join(package.folder());
    fs::create_dir(&stage)?;
    let target = stage.join(package.executable());
    if !package.windows() {
        fs::create_dir(stage.join("bin"))?;
    }
    report.tell(Phase::Extract, package.size);
    extract::unpack(package, archive, &target)?;
    extract::verify(package, &target)?;
    if !package.windows() {
        files::settle(&stage.join("bin"))?;
    }
    let mut mark = File::create_new(stage.join(package.kind.mark()))?;
    mark.write_all(package.folder().as_bytes())?;
    reach_disk(&mark)?;
    drop(mark);
    files::settle(&stage)?;
    report.interested()?;
    if directory(&folder)? {
        let program = installed(home, package)?;
        inspect(&program, false)?;
        if !package.windows() {
            files::folder(&folder.join("bin"))?;
            files::settle(&folder)?;
        }
        files::rename(&target, &program)?;
    } else {
        files::rename(&stage, &folder)?;
    }
    Ok(())
}

impl Inner {
    fn exclusive(&self, waiting: Option<&Reporter>) -> Result<File, Failure> {
        if !directory(&self.home)? {
            files::folder(&self.home)?;
        }
        let path = self.home.join(self.kind.lock());
        inspect(&path, false)?;
        let lock = File::options().read(true).write(true).create(true).truncate(false).open(path)?;
        loop {
            match held::hold(&lock) {
                Ok(()) => return Ok(lock),
                Err(TryLockError::WouldBlock) => {
                    let report = waiting.ok_or(Failure::Busy)?;
                    report.interested()?;
                    std::thread::sleep(Duration::from_millis(80));
                }
                Err(TryLockError::Error(error)) => return Err(error.into()),
            }
        }
    }

    fn selection(&self) -> Result<Option<Selection>, Failure> {
        let path = self.home.join(self.kind.active());
        if !directory(&self.home)? {
            return Ok(None);
        }
        let Some(size) = inspect(&path, false)? else { return Ok(None) };
        if size > 4096 {
            return Err(Failure::InvalidTable);
        }
        match files::read(&path) {
            Err(error) if matches!(error.kind(), io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof) => {
                Err(Failure::InvalidTable)
            }
            result => result.map_err(Failure::from),
        }
    }

    fn pin(&self, version: &str) -> Result<&Package, Failure> {
        self.pins.iter().find(|package| package.version == version).ok_or(Failure::InvalidTable)
    }

    fn verified(&self, package: &Package) -> Answer {
        self.allowed(package)?;
        let path = installed(&self.home, package)?;
        extract::verify(package, &path)?;
        self.allowed(package)?;
        Ok(Program { path, version: package.version.clone(), protocol: package.protocol })
    }

    pub(super) fn current(&self) -> Answer {
        let selection = self.selection()?.ok_or(Failure::Missing)?;
        self.verified(self.pin(&selection.active)?).map_err(|why| match why {
            Failure::Missing => Failure::Program,
            other => other,
        })
    }

    fn choose(&self, program: &Program, previous: Option<String>, refused: Option<String>) -> Result<(), Failure> {
        let active = program.version.clone();
        if previous.as_ref() != Some(&active) {
            files::write(&self.home.join(self.kind.active()), &Selection { active, previous, refused })?;
        }
        Ok(())
    }

    pub(super) fn install(&self, action: Action, report: &Reporter) -> Result<(Answer, Answer), Failure> {
        report.tell(Phase::Waiting, 0);
        let result = (|| {
            let _lock = self.exclusive(Some(report))?;
            clear_stage(self.kind, &self.home)?;
            let result = self.prepare(&action, report);
            if let Err(why) = clear_stage(self.kind, &self.home) {
                log::warn!("could not remove temporary files of {}: {why}", self.kind.name);
            }
            result
        })();
        let shown = if action == Action::Prepare && result.is_ok() {
            result.clone()
        } else {
            let current = self.current();
            if current.is_ok() || result.is_ok() { current } else { result.clone() }
        };
        Ok((result, shown))
    }

    fn prepare(&self, action: &Action, report: &Reporter) -> Answer {
        report.interested()?;
        let replaceable = *action != Action::Update && !(self.usage)().running;
        let selection = match self.selection() {
            Ok(Some(selected))
                if replaceable && self.pin(&selected.active).and_then(|pin| self.allowed(pin)).is_err() =>
            {
                None
            }
            Err(Failure::InvalidTable) if replaceable => None,
            result => result?,
        };
        if *action == Action::Update && (self.usage)().installed == 0 {
            return Err(Failure::NoPlugins);
        }
        files::remove(&self.home.join(self.kind.removing()))?;
        let package = match (action, &selection) {
            (Action::Prepare, Some(selected)) => self.pin(&selected.active)?,
            _ => &self.pins[0],
        };
        let report = &Reporter { all: package.size, ..report.clone() };
        self.allowed(package)?;
        let part = self.home.join(self.kind.part(&package.sha256));
        let local = match action {
            Action::Import(path) => Some(path),
            _ => None,
        };
        let cached = match self.verified(package) {
            Ok(program) => Some(program),
            Err(Failure::Missing | Failure::Program | Failure::Signature) => None,
            Err(why) => return Err(why),
        };
        if local.is_some() || cached.is_none() {
            let brought = match local {
                Some(path) => Some(download::import(&self.home, package, path, report)?),
                None => {
                    download::fetch(&self.net, &self.sources, package, &part, report)?;
                    None
                }
            };
            report.interested()?;
            self.allowed(package)?;
            if cached.is_none() {
                if (self.usage)().running && selection.as_ref().is_some_and(|old| old.active == package.version) {
                    return Err(Failure::Busy);
                }
                let archive = brought.as_ref().map_or(part.as_path(), |file| file.path());
                publish(&self.home, package, archive, report)?;
            }
        }
        let ready = match cached {
            Some(program) if local.is_none() => program,
            _ => self.verified(package)?,
        };
        report.interested()?;
        if selection.is_none() && *action != Action::Update {
            self.choose(&ready, None, None)?;
        }
        if local != Some(&part) {
            let _ = files::remove(&part);
        }
        Ok(ready)
    }

    pub(super) fn switch(&self, candidate: Option<Program>) -> Answer {
        let _lock = self.exclusive(None)?;
        if self.job().is_some() {
            return Err(Failure::Busy);
        }
        let selected = self.selection()?;
        let goes_back = candidate.is_none();
        let ready = match candidate {
            Some(candidate) => {
                let ready = self.verified(&self.pins[0])?;
                if candidate != ready {
                    return Err(Failure::Handshake);
                }
                ready
            }
            None => {
                let previous = selected.as_ref().and_then(|s| s.previous.as_deref()).ok_or(Failure::NoPrevious)?;
                self.verified(self.pin(previous)?)?
            }
        };
        let usage = (self.usage)();
        if usage.running || usage.installing {
            return Err(Failure::Busy);
        }
        let previous = selected.map(|value| value.active).filter(|old| self.pin(old).is_ok());
        let refused = previous.clone().filter(|_| goes_back);
        self.choose(&ready, previous, refused)?;
        let answer = Ok(ready);
        self.show(&answer);
        answer
    }

    pub(super) fn turned_down(&self, version: &str) -> Result<bool, Failure> {
        Ok(self.selection()?.is_some_and(|selected| selected.refused.as_deref() == Some(version)))
    }

    pub(super) fn drop_old(&self) -> Result<(), Failure> {
        let _lock = self.exclusive(None)?;
        if (self.usage)().running || self.job().is_some() {
            return Err(Failure::Busy);
        }
        let Some(selected) = self.selection()? else { return Ok(()) };
        let kept: Vec<_> = std::iter::once(&selected.active).chain(selected.previous.as_ref().filter(|old| selected.refused.as_ref() != Some(old)))
            .filter_map(|version| self.pin(version).ok()).map(|package| self.home.join(package.folder())).collect();
        let cache = self.cache()?;
        for part in cache.parts {
            files::remove(&part)?;
        }
        for (folder, program) in cache.programs.into_iter().filter(|(folder, _)| !kept.contains(folder)) {
            self.clear(&folder, &program)?;
        }
        clear_stage(self.kind, &self.home)?;
        Ok(())
    }

    fn only_managed(&self, folder: &Path, program: &str) -> Result<bool, Failure> {
        let mark = self.kind.mark();
        let nested = program.strip_prefix("bin/");
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { return Ok(false) };
            if name == mark || (nested.is_none() && name == program) {
                continue;
            }
            if let Some(binary) = nested && name == "bin" {
                let bin = entry.path();
                if !directory(&bin)? {
                    return Ok(false);
                }
                for child in fs::read_dir(&bin)? {
                    let child = child?;
                    if child.file_name().to_str() != Some(binary) {
                        return Ok(false);
                    }
                }
                continue;
            }
            return Ok(false);
        }
        Ok(true)
    }

    fn clear(&self, folder: &Path, program: &str) -> Result<(), Failure> {
        if self.only_managed(folder, program)? {
            let trash = staging(self.kind, &self.home)?.join("removing");
            files::remove_folder(&trash)?;
            files::rename(folder, &trash)?;
            files::remove_folder(&trash)?;
            return Ok(());
        }
        files::remove(&folder.join(program))?;
        let bin = folder.join("bin");
        if program.starts_with("bin/") && directory(&bin)? && fs::read_dir(&bin)?.next().is_none() {
            fs::remove_dir(bin)?;
        }
        files::remove(&folder.join(self.kind.mark()))?;
        if fs::read_dir(folder)?.next().is_none() {
            fs::remove_dir(folder)?;
        }
        Ok(())
    }

    fn cache(&self) -> Result<Cache, Failure> {
        let mut cache = Cache::default();
        if !directory(&self.home)? {
            return Ok(cache);
        }
        for entry in fs::read_dir(&self.home)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if let Some(hash) = name.strip_prefix(self.kind.hidden).and_then(|rest| rest.strip_prefix('-')?.strip_suffix(".part"))
                && hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit())
            {
                cache.bytes = cache.bytes.saturating_add(inspect(&entry.path(), false)?.unwrap_or(0));
                cache.parts.push(entry.path());
                continue;
            }
            let Some(rest) = name.strip_prefix(self.kind.stem).and_then(|rest| rest.strip_prefix("-v")) else { continue };
            let Some((version, target)) = rest.split_once('-') else { continue };
            if semver::Version::parse(version).is_err()
                || !self.kind.targets.contains(&target)
            {
                continue;
            }
            let folder = entry.path();
            if !directory(&folder)? || owned(self.kind, &folder).is_err() {
                continue;
            }
            if !target.starts_with("win-") {
                directory(&folder.join("bin"))?;
            }
            let program = executable(self.kind.stem, target);
            cache.bytes = cache.bytes.saturating_add(inspect(&folder.join(&program), false)?.unwrap_or(0));
            cache.programs.push((folder, program));
        }
        Ok(cache)
    }

    pub(super) fn cached_bytes(&self) -> Result<u64, Failure> {
        Ok(self.cache()?.bytes)
    }

    pub(super) fn retry_removal(&self) -> Result<(), Failure> {
        if !directory(&self.home)? || inspect(&self.home.join(self.kind.removing()), false)?.is_none() {
            return Ok(());
        }
        let _lock = self.exclusive(None)?;
        let marker = self.home.join(self.kind.removing());
        if matches!(inspect(&marker, false)?, Some(1..=16)) && files::read::<bool>(&marker)? == Some(true) {
            self.clear_cache()?;
        }
        Ok(())
    }

    pub(super) fn remove(&self) -> Result<(), Failure> {
        let _lock = self.exclusive(None)?;
        self.clear_cache()
    }

    fn clear_cache(&self) -> Result<(), Failure> {
        let cache = self.cache()?;
        let usage = (self.usage)();
        if usage.installed > 0 || usage.running || usage.installing || usage.rollback || self.job().is_some() {
            return Err(Failure::Busy);
        }
        let active = self.selection().ok().flatten()
            .and_then(|selected| self.pin(&selected.active).ok())
            .map(|package| self.home.join(package.folder()));
        let marker = self.home.join(self.kind.removing());
        files::write(&marker, &true)?;
        clear_stage(self.kind, &self.home)?;
        for part in cache.parts {
            files::remove(&part)?;
        }
        let mut current = None;
        for (folder, program) in cache.programs {
            if active.as_ref() == Some(&folder) {
                current = Some((folder, program));
            } else {
                self.clear(&folder, &program)?;
            }
        }
        files::remove(&self.home.join(self.kind.active()))?;
        if let Some((folder, program)) = current {
            self.clear(&folder, &program)?;
        }
        clear_stage(self.kind, &self.home)?;
        files::remove(&marker)?;
        self.show(&Err(Failure::Missing));
        Ok(())
    }
}

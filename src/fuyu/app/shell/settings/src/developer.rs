use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use app_kernel::{InstallError, Kernel, MANIFEST, Package, Patience, Plugin, Preferences, Source, Status, Why};
use fuyu_api::Words;

const MODE: &str = "developer_mode";
const PAUSED: &str = "developer_paused";
const MOST: usize = 64;
const LONGEST: usize = 8 * 1024;
const CHANGED: &str = "the installed plugin changed, look again";
const NOT_READY: &str = "the plugins are not running";

#[derive(Clone, Debug, PartialEq)]
pub struct Local {
    pub id: String,
    pub title: Words,
    pub folder: String,
    pub loaded_at: Option<u64>,
    pub is_on: bool,
    pub failure: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Clash {
    pub id: String,
    pub title: Words,
    pub folder: PathBuf,
    pub version: String,
    pub was: Plugin,
}

impl PartialEq for Clash {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.folder == other.folder && self.version == other.version && self.was.since == other.was.since && self.was.version == other.was.version
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Developing {
    pub is_on: bool,
    pub local: Vec<Local>,
    pub clashes: Vec<Clash>,
    pub command: [String; 2],
}

impl Developing {
    pub fn has(&self, id: &str) -> bool {
        self.local.iter().any(|local| local.id == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPackage {
    Source,
    Missing,
    TooMany,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loaded {
    pub done: Vec<Words>,
    pub clashes: usize,
    pub failed: Vec<(String, String)>,
}

#[derive(Default)]
struct Book {
    failures: BTreeMap<String, String>,
    clashes: BTreeMap<String, Clash>,
}

#[derive(Clone, Default)]
pub struct Notes(Arc<Mutex<Book>>);

impl Notes {
    fn edit<T>(&self, change: impl FnOnce(&mut Book) -> T) -> T {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn failed(&self, id: &str, said: &str) {
        self.edit(|book| {
            if book.failures.len() < MOST || book.failures.contains_key(id) {
                book.failures.insert(id.to_owned(), said.chars().take(LONGEST).collect());
            }
        });
    }

    fn settled(&self, id: &str) {
        self.edit(|book| {
            book.clashes.remove(id);
            book.failures.remove(id);
        });
    }

    fn clash(&self, clash: Clash) -> bool {
        self.edit(|book| {
            if book.clashes.len() >= MOST && !book.clashes.contains_key(&clash.id) {
                return false;
            }
            let id = clash.id.clone();
            let before = book.clashes.insert(id, clash.clone());
            before.is_none_or(|before| before.folder != clash.folder)
        })
    }
}

#[derive(Clone)]
pub struct Developer {
    kernel: Option<Arc<Kernel>>,
    kept: Preferences,
    notes: Notes,
}

fn loaded_at(plugin: &Plugin) -> Option<u64> {
    let changed = std::fs::metadata(&plugin.folder).ok()?.modified().ok()?;
    changed.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis().try_into().ok()
}

fn folder_of(plugin: &Plugin) -> Option<&str> {
    match &plugin.source {
        Source::Developer(folder) => Some(folder),
        Source::Official | Source::Market | Source::File => None,
    }
}

pub fn packages_in(folder: &Path) -> Result<Vec<PathBuf>, NoPackage> {
    if folder.join(MANIFEST).is_file() {
        return Ok(vec![folder.to_owned()]);
    }
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.join(MANIFEST).is_file() {
            if found.len() == MOST {
                return Err(NoPackage::TooMany);
            }
            found.push(path);
        }
    }
    found.sort();
    if !found.is_empty() {
        return Ok(found);
    }
    let is_source = ["Cargo.toml", "package.json"].iter().any(|name| folder.join(name).is_file());
    Err(if is_source { NoPackage::Source } else { NoPackage::Missing })
}

fn command(program: &Path) -> [String; 2] {
    let ending = std::env::consts::EXE_SUFFIX;
    let shipped = [format!("fuyu-cli{ending}"), format!("bin/fuyu{ending}")].map(|name| name.split('/').fold(program.with_file_name(""), |path, part| path.join(part)));
    let found = shipped.iter().find(|path| path.is_file());
    let app = program.ancestors().find(|path| path.extension().is_some_and(|ending| ending == "app")).unwrap_or(program);
    let call = if cfg!(windows) { "& " } else { "" };
    let tool = found.map_or_else(|| "fuyu".to_owned(), |path| format!("{call}\"{}\"", path.display()));
    [format!("{tool} plugin dev "), format!(" --app \"{}\"", app.display())]
}

impl Developer {
    pub fn new(kernel: Option<Arc<Kernel>>, kept: Preferences, notes: Notes) -> Self {
        Self { kernel, kept, notes }
    }

    fn kernel(&self) -> Result<&Arc<Kernel>, String> {
        self.kernel.as_ref().ok_or_else(|| NOT_READY.to_owned())
    }

    pub fn is_on(&self) -> bool {
        self.kept.get(MODE).ok().flatten().unwrap_or(false)
    }

    pub fn built(&self, id: &str, failure: &str) {
        self.notes.failed(id, failure);
    }

    pub fn now(&self) -> Developing {
        let plugins = self.kernel.as_ref().map(|kernel| kernel.plugins()).unwrap_or_default();
        self.read(&plugins)
    }

    pub(crate) fn read(&self, plugins: &[Plugin]) -> Developing {
        let (failures, clashes) = self.notes.edit(|book| {
            book.clashes.retain(|id, clash| {
                let now = plugins.iter().find(|plugin| *plugin.id == **id && folder_of(plugin).is_none());
                now.map(|now| clash.was = now.clone()).is_some()
            });
            (book.failures.clone(), book.clashes.values().cloned().collect())
        });
        let mut mine: Vec<&Plugin> = plugins.iter().filter(|plugin| folder_of(plugin).is_some()).collect();
        mine.sort_by_cached_key(|plugin| {
            let head = plugin.manifest.as_ref().and_then(|manifest| manifest.part_of()).map(str::to_owned);
            (head.clone().unwrap_or_else(|| plugin.id.to_string()), head.is_some(), plugin.id.to_string())
        });
        let local = mine.into_iter().filter_map(|plugin| {
            let folder = folder_of(plugin)?.to_owned();
            let id = plugin.id.to_string();
            let title = plugin.manifest.as_ref().map_or_else(|| Words::new(id.clone(), id.clone()), |manifest| manifest.title.clone());
            let failure = failures.get(&id).cloned();
            Some(Local { id, title, folder, loaded_at: loaded_at(plugin), is_on: !matches!(plugin.status, Status::Off { .. }), failure })
        }).collect();
        let command = std::env::current_exe().map(|program| command(&program)).unwrap_or_default();
        Developing { is_on: self.is_on(), local, clashes, command }
    }

    pub async fn load(&self, folder: PathBuf) -> Result<Loaded, NoPackage> {
        let mut loaded = Loaded::default();
        for package in packages_in(&folder)? {
            self.load_one(package, &mut loaded).await;
        }
        Ok(loaded)
    }

    async fn load_one(&self, folder: PathBuf, loaded: &mut Loaded) {
        let name = folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned();
        let read = Package::read(&folder);
        let package = match read {
            Ok(package) => package,
            Err(why) => return loaded.failed.push((name, why)),
        };
        let title = package.manifest.title.clone();
        match self.take(&package, false).await {
            Ok(Taken::Loaded) => match self.wake(&package.id).await {
                Ok(()) => loaded.done.push(title),
                Err(why) => loaded.failed.push((package.id.to_string(), why)),
            },
            Ok(Taken::Clashes { .. }) => loaded.clashes += 1,
            Err(why) => loaded.failed.push((package.id.to_string(), why)),
        }
    }

    pub async fn take(&self, package: &Package, replaces: bool) -> Result<Taken, String> {
        let kernel = self.kernel()?;
        let was = kernel.plugins().into_iter().find(|plugin| plugin.id == package.id);
        if let Some(was) = was.filter(|was| !replaces && folder_of(was).is_none()) {
            let title = package.manifest.title.clone();
            let clash = Clash {
                id: package.id.to_string(), title, folder: package.folder.clone(),
                version: package.manifest.version.clone(), was,
            };
            return Ok(Taken::Clashes { is_new: self.notes.clash(clash) });
        }
        let takes_over = kernel.plugins().iter().any(|plugin| plugin.id == package.id && folder_of(plugin).is_none());
        let result = kernel.develop(package.folder.clone()).await;
        self.keep(&package.id, result.map(drop))?;
        if takes_over {
            self.wake(&package.id).await?;
        }
        Ok(Taken::Loaded)
    }

    fn keep(&self, id: &str, result: Result<(), String>) -> Result<(), String> {
        match &result {
            Ok(()) => self.notes.settled(id),
            Err(why) => self.notes.failed(id, why),
        }
        result
    }

    pub async fn replace(&self, clash: &Clash) -> Result<(), String> {
        let source = Source::developer(&clash.folder);
        let done = self.kernel()?.install_checked(clash.folder.clone(), source, Patience::User, Some(clash.was.clone())).await;
        let result = done.map(drop).map_err(|error| match error {
            InstallError::Changed => CHANGED.to_owned(),
            InstallError::Failed(why) | InstallError::Refused(why) => why,
        });
        self.keep(&clash.id, result)?;
        self.wake(&clash.id).await
    }

    async fn wake(&self, id: &str) -> Result<(), String> {
        let kernel = self.kernel()?;
        if kernel.status(id) != Some(Status::Off { why: Some(Why::User) }) {
            return Ok(());
        }
        kernel.turn_on(id).await
    }

    pub fn leave(&self, clash: &Clash) {
        self.notes.edit(|book| {
            if book.clashes.get(&clash.id) == Some(clash) {
                book.clashes.remove(&clash.id);
            }
        });
    }

    pub async fn reload(&self, shown: &Local) -> Result<(), String> {
        self.still(shown)?;
        let result = self.kernel()?.develop(PathBuf::from(&shown.folder)).await.map(drop);
        self.keep(&shown.id, result)
    }

    pub async fn remove(&self, shown: &Local) -> Result<(), String> {
        self.still(shown)?;
        self.kernel()?.uninstall(&shown.id, true).await?;
        self.notes.settled(&shown.id);
        Ok(())
    }

    fn still(&self, shown: &Local) -> Result<(), String> {
        let plugins = self.kernel()?.plugins();
        let same = plugins.iter().any(|plugin| *plugin.id == *shown.id && folder_of(plugin) == Some(&shown.folder));
        same.then_some(()).ok_or_else(|| CHANGED.to_owned())
    }

    pub async fn set_on(&self, on: bool) -> Result<(), String> {
        if on { self.open().await } else { self.shut().await }
    }

    async fn shut(&self) -> Result<(), String> {
        if !self.is_on() {
            return Ok(());
        }
        self.kept.set(MODE, &false)?;
        let kernel = self.kernel()?;
        let paused: Vec<String> = kernel.plugins().iter()
            .filter(|plugin| folder_of(plugin).is_some() && !matches!(plugin.status, Status::Off { .. }))
            .map(|plugin| plugin.id.to_string()).collect();
        self.kept.set(PAUSED, &paused)?;
        self.notes.edit(|book| book.clashes.clear());
        let mut result = Ok(());
        for id in paused {
            result = result.and(kernel.turn_off(&id, Why::User).await);
        }
        result
    }

    async fn open(&self) -> Result<(), String> {
        self.kept.set(MODE, &true)?;
        let paused = self.kept.get::<Vec<String>>(PAUSED)?.unwrap_or_default();
        self.kept.set(PAUSED, &Vec::<String>::new())?;
        let kernel = self.kernel()?;
        let waiting: Vec<_> = kernel.plugins().into_iter()
            .filter(|plugin| folder_of(plugin).is_some() && plugin.status == Status::Off { why: Some(Why::User) } && paused.contains(&plugin.id.to_string()))
            .collect();
        let mut result = Ok(());
        for plugin in waiting {
            result = result.and(kernel.turn_on(&plugin.id).await);
        }
        result
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    Loaded,
    Clashes { is_new: bool },
}

#[cfg(test)]
mod tests;

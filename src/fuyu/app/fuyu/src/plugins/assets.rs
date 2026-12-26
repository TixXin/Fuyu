use std::{
    path::{Component, Path, PathBuf},
    collections::HashMap,
    io::Read,
    sync::{Arc, Mutex, PoisonError},
};

use app_kernel::{Kernel, Plugin};
use app_kit::icon::IconSource;
use gpui::SharedString;

use super::pictures;

const MOST: u64 = 1 << 20;

fn inside(folder: &Path, path: &str) -> Option<PathBuf> {
    let relative = Path::new(path);
    let plain = !path.contains(":") && relative.components().all(|part| matches!(part, Component::Normal(_)));
    plain.then(|| folder.join(relative))
}

fn folder(kernel: &Kernel, plugin: &str) -> Option<PathBuf> {
    kernel.plugins().into_iter().find(|one| *one.id == *plugin).map(|one| one.folder)
}

fn current(kernel: &Arc<Kernel>, plugin: Arc<str>) -> impl Fn() -> Option<PathBuf> + 'static {
    let kernel = Arc::downgrade(kernel);
    move || folder(&*kernel.upgrade()?, &plugin)
}

pub fn pictures(kernel: &Arc<Kernel>, plugin: Arc<str>, data: Option<PathBuf>) -> impl Fn(&str) -> Option<SharedString> + 'static {
    let folder = current(kernel, plugin.clone());
    let own = data.map(|root| root.join(&*plugin));
    move |path| picture(&plugin, own.as_deref(), &folder, path)
}

fn picture(plugin: &str, data: Option<&Path>, package: &dyn Fn() -> Option<PathBuf>, path: &str) -> Option<SharedString> {
    if let Some(id) = path.strip_prefix("blob:") {
        return id.parse().ok().map(|id| pictures::of_blob(plugin, id));
    }
    let file = match path.strip_prefix("data:") {
        Some(rest) => inside(data?, rest),
        None => inside(&package()?, path),
    };
    file?.into_os_string().into_string().ok().map(SharedString::from)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    plugin: Arc<str>,
    version: String,
    file: PathBuf,
}

#[derive(Default)]
struct Cache {
    items: HashMap<Key, Entry>,
    bytes: usize,
    serial: u64,
}

struct Entry {
    serial: u64,
    data: Option<Arc<[u8]>>,
}

#[derive(Clone)]
pub(super) struct Svgs {
    cache: Arc<Mutex<Cache>>,
    slots: Arc<tokio::sync::Semaphore>,
}

impl Default for Svgs {
    fn default() -> Self {
        Self { cache: Arc::default(), slots: Arc::new(tokio::sync::Semaphore::new(2)) }
    }
}

impl Svgs {
    pub fn of(&self, plugin: &Plugin) -> impl Fn(&str) -> Option<IconSource> + 'static + use<> {
        let (id, version, folder) = (plugin.id.clone(), plugin.version.clone(), plugin.folder.clone());
        let cache = self.clone();
        move |path| cache.icon(&id, &version, &folder, path)
    }

    pub fn following(&self, kernel: &Arc<Kernel>, plugin: Arc<str>) -> impl Fn(&str) -> Option<IconSource> + 'static + use<> {
        let kernel = Arc::downgrade(kernel);
        let cache = self.clone();
        move |path| {
            let current = kernel.upgrade()?.plugins().into_iter().find(|one| one.id == plugin)?;
            cache.icon(&plugin, &current.version, &current.folder, path)
        }
    }

    pub fn forget(&self, plugin: &str) {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        cache.items.retain(|key, _| &*key.plugin != plugin);
        cache.bytes = cache.items.values().filter_map(|entry| entry.data.as_ref()).map(|bytes| bytes.len()).sum();
    }

    fn icon(&self, plugin: &Arc<str>, version: &str, folder: &Path, path: &str) -> Option<IconSource> {
        let file = inside(folder, path)?;
        let id = format!("{plugin} {version} {}", file.display());
        let key = Key { plugin: plugin.clone(), version: version.to_owned(), file };
        let cache = self.clone();
        Some(IconSource::DeferredSvg(id.into(), Arc::new(move |cx| {
            let serial = {
                let mut held = cache.cache.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(found) = held.items.get(&key) {
                    return found.data.clone();
                }
                if held.items.len() >= 1024 || held.bytes >= 16 << 20 {
                    return None;
                }
                held.serial += 1;
                let serial = held.serial;
                held.items.insert(key.clone(), Entry { serial, data: None });
                serial
            };
            let (key, cache) = (key.clone(), cache.clone());
            let path = key.file.clone();
            let executor = cx.background_executor().clone();
            cx.spawn(async move |cx| {
                let Ok(slot) = cache.slots.clone().acquire_owned().await else { return };
                let (Some(bytes), _slot) = executor.spawn(async move { (read_svg(&path), slot) }).await else { return };
                let mut held = cache.cache.lock().unwrap_or_else(PoisonError::into_inner);
                if held.items.get(&key).is_some_and(|entry| entry.serial == serial) && held.bytes + bytes.len() <= 16 << 20 {
                    held.bytes += bytes.len();
                    held.items.insert(key, Entry { serial, data: Some(bytes) });
                    drop(held);
                    cx.update(|cx| cx.refresh_windows());
                }
            }).detach();
            None
        })))
    }
}

fn read_svg(path: &Path) -> Option<Arc<[u8]>> {
    let file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MOST {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MOST + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MOST).then(|| Arc::from(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn svg_loading_is_deferred_and_shared_only_within_a_version(cx: &mut gpui::TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let cache = Svgs::default();
        let open = |version| {
            let icon = cache.icon(&Arc::from("one"), version, folder.path(), "a.svg").unwrap();
            let IconSource::DeferredSvg(_, load) = icon else { panic!("expected deferred svg") };
            load
        };
        let first = open("1");
        let path = folder.path().join("a.svg");
        std::fs::write(&path, "old").unwrap();
        assert!(cx.update(|cx| first(cx)).is_none());
        cx.run_until_parked();
        std::fs::write(&path, "new").unwrap();
        assert_eq!(cx.update(|cx| open("1")(cx)).as_deref(), Some(&b"old"[..]));
        assert!(cx.update(|cx| open("2")(cx)).is_none());
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| open("2")(cx)).as_deref(), Some(&b"new"[..]));
    }

    #[test]
    fn a_picture_may_come_from_the_package_the_data_folder_or_a_blob() {
        let package = || Some(PathBuf::from("package"));
        let find = |path: &str| picture("@a/one", Some(Path::new("data")), &package, path);
        let file = |folder: &str, rest: &str| Some(SharedString::from(Path::new(folder).join(rest).display().to_string()));
        assert_eq!(find("a.png"), file("package", "a.png"));
        assert_eq!(find("data:thumbs/a.png"), file("data", "thumbs/a.png"));
        assert_eq!(find("blob:7"), Some(pictures::of_blob("@a/one", 7)));
        for refused in ["data:../other/a.png", "data:C:/a.png", "blob:", "blob:x"] {
            assert_eq!(find(refused), None, "{refused}");
        }
        assert_eq!(picture("@a/one", None, &package, "data:a.png"), None);
    }

    #[test]
    fn only_paths_inside_the_plugin_folder_are_read() {
        let folder = Path::new("home");
        assert_eq!(inside(folder, "assets/icon.svg"), Some(folder.join("assets/icon.svg")));
        for outside in ["../secret", "assets/../../secret", "/etc/passwd", "C:/secret", "./icon.svg"] {
            assert_eq!(inside(folder, outside), None, "{outside}");
        }
    }
}

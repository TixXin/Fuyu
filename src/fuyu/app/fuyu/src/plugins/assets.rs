use std::{
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use app_kernel::Kernel;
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

pub fn of(kernel: &Kernel, plugin: &str) -> impl Fn(&str) -> Option<Arc<[u8]>> + 'static {
    let folder = folder(kernel, plugin);
    read(move || folder.clone())
}

pub fn following(kernel: &Arc<Kernel>, plugin: Arc<str>) -> impl Fn(&str) -> Option<Arc<[u8]>> + 'static {
    read(current(kernel, plugin))
}

fn read(folder: impl Fn() -> Option<PathBuf> + 'static) -> impl Fn(&str) -> Option<Arc<[u8]>> + 'static {
    move |path| {
        let file = inside(&folder()?, path)?;
        let small = std::fs::metadata(&file).is_ok_and(|meta| meta.is_file() && meta.len() <= MOST);
        small.then(|| std::fs::read(file).ok()).flatten().map(Arc::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_from_wherever_the_plugin_is_now() {
        let (old, new) = (tempfile::tempdir().expect("a folder"), tempfile::tempdir().expect("a folder"));
        std::fs::write(old.path().join("a.svg"), "old").expect("written");
        std::fs::write(new.path().join("a.svg"), "new").expect("written");
        let at = std::rc::Rc::new(std::cell::RefCell::new(old.path().to_path_buf()));
        let now = at.clone();
        let read = read(move || Some(now.borrow().clone()));
        assert_eq!(read("a.svg").as_deref(), Some(&b"old"[..]));
        at.replace(new.path().to_path_buf());
        assert_eq!(read("a.svg").as_deref(), Some(&b"new"[..]));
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

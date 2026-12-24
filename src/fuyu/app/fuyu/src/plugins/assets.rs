use std::{
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use app_kernel::Kernel;

const MOST: u64 = 1 << 20;

fn inside(folder: &Path, path: &str) -> Option<PathBuf> {
    let relative = Path::new(path);
    let plain = relative.components().all(|part| matches!(part, Component::Normal(_)));
    plain.then(|| folder.join(relative))
}

pub fn of(kernel: &Kernel, plugin: &str) -> impl Fn(&str) -> Option<Arc<[u8]>> + 'static {
    let folder = kernel.plugins().into_iter().find(|one| *one.id == *plugin).map(|one| one.folder);
    move |path| {
        let file = inside(folder.as_deref()?, path)?;
        let small = std::fs::metadata(&file).is_ok_and(|meta| meta.is_file() && meta.len() <= MOST);
        small.then(|| std::fs::read(file).ok()).flatten().map(Arc::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_paths_inside_the_plugin_folder_are_read() {
        let folder = Path::new("home");
        assert_eq!(inside(folder, "assets/icon.svg"), Some(folder.join("assets/icon.svg")));
        for outside in ["../secret", "assets/../../secret", "/etc/passwd", "C:/secret", "./icon.svg"] {
            assert_eq!(inside(folder, outside), None, "{outside}");
        }
    }
}

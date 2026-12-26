use std::{
    path::Path,
    sync::{Arc, Weak},
};

use crate::{Kernel, MANIFEST, News, files, lock, shared::Shared};

#[derive(Clone)]
pub struct Launched(Weak<Shared>);

impl Launched {
    pub fn log(&self, plugin: &str, line: String) {
        if let Some(shared) = self.0.upgrade() {
            let plugin = Arc::from(plugin);
            shared.tell(News::Log { plugin, line });
        }
    }

    pub fn is_copy_of(&self, plugin: &str, folder: &Path) -> bool {
        let Some(shared) = self.0.upgrade() else {
            return false;
        };
        let Some(package) = lock(&shared.launched).get(plugin).cloned() else {
            return false;
        };
        let Some(code) = package.code.as_deref().and_then(Path::file_name) else {
            return false;
        };
        [std::ffi::OsStr::new(MANIFEST), code].into_iter().all(|name| {
            let ours = files::read(&folder.join(name)).ok().flatten();
            ours.is_some() && ours == files::read(&package.folder.join(name)).ok().flatten()
        })
    }
}

impl Kernel {
    pub fn launched(&self) -> Launched {
        Launched(Arc::downgrade(&self.0))
    }
}

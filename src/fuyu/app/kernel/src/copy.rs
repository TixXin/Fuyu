use std::{
    path::Path,
    sync::{Arc, Mutex, OnceLock, Weak, atomic::AtomicBool},
};

use crate::{Kernel, MANIFEST, News, Package, Source, Status, files, lock, shared::Shared};

pub(crate) type Verify = Arc<dyn Fn(&Package) -> Option<String> + Send + Sync>;

pub(crate) struct Run {
    pub package: Arc<Package>,
    pub digest: OnceLock<String>,
    pub unit: Weak<Mutex<Status>>,
    number: u64,
    pub stopping: AtomicBool,
}

impl Run {
    pub fn new(package: Arc<Package>, unit: &Arc<Mutex<Status>>, number: u64) -> Self {
        Self {
            package, digest: OnceLock::new(), unit: Arc::downgrade(unit), number,
            stopping: AtomicBool::new(false),
        }
    }

    pub fn matches(&self, unit: &Arc<Mutex<Status>>, number: u64, package: &Arc<Package>) -> bool {
        self.number == number && self.unit.ptr_eq(&Arc::downgrade(unit)) && Arc::ptr_eq(&self.package, package)
    }
}

#[derive(Clone)]
pub struct Launched(Weak<Shared>);

impl Launched {
    pub fn log(&self, plugin: &str, line: String) {
        if let Some(shared) = self.0.upgrade() {
            let plugin = Arc::from(plugin);
            shared.tell(News::Log { plugin, line });
        }
    }

    pub fn is_verified_market_copy(&self, plugin: &str) -> bool {
        let Some(shared) = self.0.upgrade() else { return false };
        let Some(run) = lock(&shared.launched).get(plugin).cloned() else { return false };
        let Some(digest) = run.digest.get() else { return false };
        let Some(verify) = shared.verify_market.get() else { return false };
        if verify(&run.package).as_ref() != Some(digest) {
            return false;
        }
        let book = lock(&shared.book);
        let Some(entry) = book.roster.plugins.get(plugin) else { return false };
        book.roster.on(plugin)
            && entry.source() == Source::Official
            && entry.updating.is_none()
            && entry.market_digest.as_ref() == Some(digest)
            && entry.version == run.package.manifest.version
            && entry.runtime == run.package.manifest.runtime
            && book.packages.get(plugin).is_some_and(|now| Arc::ptr_eq(now, &run.package))
            && lock(&shared.launched).get(plugin).is_some_and(|now| Arc::ptr_eq(now, &run))
    }

    pub fn is_copy_of(&self, plugin: &str, folder: &Path) -> bool {
        let Some(shared) = self.0.upgrade() else {
            return false;
        };
        let Some(run) = lock(&shared.launched).get(plugin).cloned() else {
            return false;
        };
        let package = &run.package;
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
    pub fn verify_market_packages(&self, verify: impl Fn(&Package) -> Option<String> + Send + Sync + 'static) {
        let _ = self.0.verify_market.set(Arc::new(verify));
    }

    pub fn launched(&self) -> Launched {
        Launched(Arc::downgrade(&self.0))
    }
}

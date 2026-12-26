use std::fs;

use app_kernel::{MANIFEST, Package, Source};

use super::{files, names::is_sound};
use crate::{
    Vouched,
    market::Key,
    package::{FILES_LIMIT, WHOLE_LIMIT, signed},
};

impl Vouched {
    pub fn installed_digest(package: &Package, trusted: &[Key]) -> Option<String> {
        let root = &package.folder;
        if Source::File.may_bring(&package.id).is_ok() || !root.symlink_metadata().ok()?.is_dir() {
            return None;
        }
        let code = package.code.as_ref()?.file_name()?.to_str()?;
        let mut signature = None;
        let mut sums = Vec::new();
        let mut folders = vec![String::new()];
        let (mut count, mut bytes) = (0, 0_u64);
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(root.join(&folder)).ok()? {
                let entry = entry.ok()?;
                let name = format!("{folder}{}", entry.file_name().to_str()?);
                count += 1;
                if count > FILES_LIMIT || !is_sound(&name) {
                    return None;
                }
                let meta = entry.path().symlink_metadata().ok()?;
                if meta.is_dir() {
                    folders.push(name + "/");
                    continue;
                }
                bytes = bytes.checked_add(meta.len())?;
                if !meta.is_file() || bytes > WHOLE_LIMIT {
                    return None;
                }
                if name == signed::FILE {
                    signature = Some(fs::read(entry.path()).ok()?);
                } else {
                    sums.push((name, files::look(&entry.path()).ok()?.sum));
                }
            }
        }
        if ![MANIFEST, code].iter().all(|required| sums.iter().any(|(name, _)| name == *required)) {
            return None;
        }
        let digest = signed::digest(&sums);
        let signed = signed::by_the_market(&signature?, &digest, trusted)?;
        let current = Package::read(root).ok()?;
        (signed.id.as_str() == package.id.as_ref()
            && signed.version == package.manifest.version
            && current.manifest == package.manifest
            && current.code == package.code)
            .then_some(digest)
    }
}

use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

use app_system_base::path::from_slash;

pub(super) struct Search {
    pub(super) path: OsString,
    extensions: Vec<String>,
}

impl Search {
    pub(super) fn new(path: &OsStr, extensions: Vec<String>) -> Self {
        Self {
            path: path.to_owned(),
            extensions,
        }
    }

    pub(super) fn find(&self, name: &str, folder: Option<&Path>) -> Option<PathBuf> {
        if name.is_empty() {
            return None;
        }
        let named = from_slash(name);
        let is_path = name.contains('/') || (cfg!(windows) && name.contains(['\\', ':']));
        if is_path {
            if named.is_absolute() {
                return self.file(&named);
            }
            return self.file(&folder?.join(named));
        }
        std::env::split_paths(&self.path)
            .filter(|folder| folder.is_absolute())
            .find_map(|folder| self.file(&folder.join(&named)))
    }

    fn file(&self, base: &Path) -> Option<PathBuf> {
        if self.extensions.is_empty() {
            return runs(base).then(|| base.to_owned());
        }
        let text = base.as_os_str().to_string_lossy().to_ascii_lowercase();
        if self
            .extensions
            .iter()
            .any(|extension| text.ends_with(extension))
            && base.is_file()
        {
            return Some(base.to_owned());
        }
        self.extensions.iter().find_map(|extension| {
            let mut tried = base.as_os_str().to_owned();
            tried.push(extension);
            let tried = PathBuf::from(tried);
            tried.is_file().then_some(tried)
        })
    }
}

#[cfg(unix)]
fn runs(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    file.metadata()
        .is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn runs(file: &Path) -> bool {
    file.is_file()
}

#[cfg(test)]
mod tests {
    use app_system_base::{path::to_slash, test_dir::TestDir};

    use super::*;

    #[test]
    fn a_name_takes_the_first_folder_and_the_first_extension_that_fit() {
        let first = TestDir::new("which-first");
        let second = TestDir::new("which-second");
        for file in ["tool", "tool.ps1", "tool.cmd", "node.v22.exe"] {
            std::fs::write(first.join(file), "").unwrap();
        }
        std::fs::write(second.join("tool.exe"), "").unwrap();
        let path = std::env::join_paths([Path::new("relative"), first.path(), second.path()]);
        let search = Search::new(&path.unwrap(), vec![".exe".into(), ".cmd".into()]);
        assert_eq!(search.find("tool", None), Some(first.join("tool.cmd")));
        assert_eq!(search.find("tool.exe", None), Some(second.join("tool.exe")));
        assert_eq!(
            search.find("node.v22", None),
            Some(first.join("node.v22.exe"))
        );
        assert_eq!(search.find("tool.ps1", None), None);
        assert_eq!(search.find("missing", None), None);
        assert_eq!(search.find("", None), None);
        let full = to_slash(&second.join("tool"));
        assert_eq!(search.find(&full, None), Some(second.join("tool.exe")));
        assert_eq!(search.find("./tool", None), None);
        let beside = search.find("./tool", Some(second.path())).unwrap();
        assert_eq!(beside.file_name(), Some(OsStr::new("tool.exe")));
    }
}

use std::path::{Path, PathBuf};

use app_market::moving::Disk;

#[cfg_attr(windows, path = "disk/win.rs")]
#[cfg_attr(target_os = "macos", path = "disk/mac.rs")]
mod os;

pub fn kind(folder: &Path) -> Disk {
    let real: Option<PathBuf> = folder.ancestors().find_map(|existing| std::fs::canonicalize(existing).ok());
    os::kind(&real.unwrap_or_else(|| folder.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_is_not_there_yet_counts_as_the_disk_it_would_be_on() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(kind(&home.path().join("not/there/yet")), kind(home.path()));
        assert_ne!(kind(home.path()), Disk::Network);
    }

    #[cfg(windows)]
    #[test]
    fn a_share_is_on_the_network() {
        for share in [r"\\server\share\fuyu", r"\\?\UNC\server\share\fuyu"] {
            assert_eq!(os::kind(Path::new(share)), Disk::Network, "{share}");
        }
    }
}

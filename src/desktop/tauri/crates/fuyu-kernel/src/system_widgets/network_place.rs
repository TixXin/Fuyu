use std::path::{Component, Path, PathBuf};

const MAX_LINKS: usize = 40;

pub fn leads_to_network(path: &Path) -> bool {
    follow(path, &system::is_remote, &|place| std::fs::read_link(place).ok(), &system::shortcut_target)
}

type Remote<'a> = &'a dyn Fn(&Path) -> bool;
type Target<'a> = &'a dyn Fn(&Path) -> Option<PathBuf>;

fn follow(path: &Path, remote: Remote, link: Target, shortcut: Target) -> bool {
    let mut path = path.to_path_buf();
    for _ in 0..MAX_LINKS {
        if remote(&path) {
            return true;
        }
        match next_target(&path, remote, link, shortcut) {
            Next::Remote => return true,
            Next::Local => return false,
            Next::Elsewhere(target) => path = target,
        }
    }
    true
}

enum Next {
    Remote,
    Local,
    Elsewhere(PathBuf),
}

fn next_target(path: &Path, remote: Remote, link: Target, shortcut: Target) -> Next {
    let mut at = PathBuf::new();
    let mut parts = path.components();
    while let Some(part) = parts.next() {
        match part {
            Component::CurDir => continue,
            Component::ParentDir => {
                at.pop();
                continue;
            }
            Component::Prefix(_) | Component::RootDir => {
                at.push(part);
                continue;
            }
            Component::Normal(_) => at.push(part),
        }
        if remote(&at) {
            return Next::Remote;
        }
        if let Some(target) = link(&at) {
            at.pop();
            return Next::Elsewhere(at.join(target).join(parts.as_path()));
        }
    }
    shortcut(&at).map_or(Next::Local, Next::Elsewhere)
}

#[cfg(windows)]
mod system {
    use std::path::{Component, Path, PathBuf, Prefix};

    use fuyu_platform::win32::drive;

    use super::super::shortcut_file;
    use crate::cc_connect::locate::is_network_path;

    const HOPS: usize = 4;

    pub fn is_remote(path: &Path) -> bool {
        remote_within(path, HOPS)
    }

    fn remote_within(path: &Path, hops: usize) -> bool {
        let Some(Component::Prefix(prefix)) = path.components().next() else { return is_network_path(path) };
        let root = format!(r"{}\", prefix.as_os_str().to_string_lossy());
        match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                drive::is_remote(&root) || drive::substituted(char::from(letter)).is_some_and(|target| hops == 0 || remote_within(&target, hops - 1))
            }
            Prefix::Verbatim(name) if name.to_string_lossy().to_ascii_lowercase().starts_with("volume{") => drive::is_remote(&root),
            _ => true,
        }
    }

    pub fn shortcut_target(path: &Path) -> Option<PathBuf> {
        let is_shortcut = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("lnk"));
        is_shortcut.then(|| std::fs::read(path).ok()).flatten().and_then(|bytes| shortcut_file::target(&bytes))
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::path::{Path, PathBuf};

    use fuyu_platform::macos::volume::{self, Mount};

    use crate::cc_connect::locate::is_network_path;

    const DATA_VOLUME: &str = "/system/volumes/data";
    const VOLUMES: &str = "/volumes";

    pub fn is_remote(path: &Path) -> bool {
        is_network_path(path) || on_remote_mount(path, &volume::mounts())
    }

    fn folded(path: &Path) -> PathBuf {
        let lower = PathBuf::from(path.to_string_lossy().to_lowercase());
        match lower.strip_prefix(DATA_VOLUME) {
            Ok(rest) if !rest.as_os_str().is_empty() => Path::new("/").join(rest),
            _ => lower,
        }
    }

    pub(super) fn on_remote_mount(path: &Path, mounts: &[Mount]) -> bool {
        let path = folded(path);
        if ["/net", "/network"].iter().any(|automatic| path.starts_with(automatic)) {
            return true;
        }
        let nearest = mounts.iter().map(|mount| (folded(&mount.at), mount.local)).filter(|(at, _)| path.starts_with(at)).max_by_key(|(at, _)| at.components().count());
        let unknown_volume = path.strip_prefix(VOLUMES).is_ok_and(|rest| !rest.as_os_str().is_empty() && !rest.to_string_lossy().is_ascii())
            && !nearest.as_ref().is_some_and(|(at, _)| at.starts_with(VOLUMES))
            && mounts.iter().any(|mount| !mount.local && !mount.at.to_string_lossy().is_ascii());
        unknown_volume || nearest.map_or(path.is_absolute(), |(_, local)| !local)
    }

    pub fn shortcut_target(_path: &Path) -> Option<PathBuf> {
        None
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    use std::path::{Path, PathBuf};

    pub fn is_remote(path: &Path) -> bool {
        crate::cc_connect::locate::is_network_path(path)
    }

    pub fn shortcut_target(_path: &Path) -> Option<PathBuf> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{follow, leads_to_network};
    use std::{
        cell::RefCell,
        path::{Path, PathBuf},
    };

    #[test]
    fn links_are_followed_one_step_at_a_time_and_a_remote_place_is_never_read() {
        let base = if cfg!(windows) { "C:/" } else { "/" };
        let at = |rest: &str| PathBuf::from(format!("{base}{rest}"));
        let links = [("tools", at("share")), ("near", PathBuf::from("apps")), ("loop", at("loop")), ("apps/up", PathBuf::from("../share/x")), ("menu/tool.lnk", at("share/tool.exe")), ("menu/own.lnk", at("apps/own.exe"))]
            .map(|(from, to)| (at(from), to));
        let read = RefCell::new(Vec::new());
        let target = |path: &Path| {
            read.borrow_mut().push(path.to_path_buf());
            links.iter().find(|(from, _)| from == path).map(|(_, to)| to.clone())
        };
        let link = |path: &Path| target(path).filter(|_| path.extension().is_none());
        let shortcut = |path: &Path| target(path).filter(|_| path.extension().is_some());
        let share = at("share");
        let remote = |path: &Path| path.starts_with(&share);
        for (path, expected) in [
            ("share/tool.exe", true),
            ("tools/tool.exe", true),
            ("apps/up/tool.exe", true),
            ("near/up/tool.exe", true),
            ("menu/tool.lnk", true),
            ("loop/tool.exe", true),
            ("near/own.exe", false),
            ("menu/own.lnk", false),
            ("missing/own.exe", false),
        ] {
            assert_eq!(follow(&at(path), &remote, &link, &shortcut), expected, "{path}");
        }
        assert!(!read.borrow().iter().any(|path| path.starts_with(&share)), "nothing on the share is touched before the user agreed");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_mounted_share_is_a_network_place_and_an_external_disk_is_not() {
        use super::system::on_remote_mount;
        use fuyu_platform::macos::volume::Mount;
        let mounts = [("/", true), ("/System/Volumes/Data", true), ("/Volumes/USB", true), ("/Volumes/Team", false), ("/Volumes/资料", false), ("/Users/me/mnt", false), ("/System/Volumes/Data/home", false)]
            .map(|(at, local)| Mount { at: PathBuf::from(at), local });
        for (path, expected) in [
            ("/Volumes/Team/Tool.app", true),
            ("/volumes/team/Tool.app", true),
            ("/System/Volumes/Data/Volumes/Team/Tool.app", true),
            ("/Volumes/资料/Tool.app", true),
            ("/Volumes/Cafe\u{301}/Tool.app", true),
            ("/Users/me/mnt/Tool.app", true),
            ("/home/x/Tool.app", true),
            ("/net/server/Tool.app", true),
            ("/Volumes/USB/Tool.app", false),
            ("/Volumes/Teamwork/Tool.app", false),
            ("/Applications/Tool.app", false),
            ("/Network.app", false),
        ] {
            assert_eq!(on_remote_mount(Path::new(path), &mounts), expected, "{path}");
        }
        assert!(!leads_to_network(Path::new("/System/Applications/Calculator.app")));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_on_disk_to_a_network_place_is_found() {
        let dir = std::env::temp_dir().join(format!("fuyu-network-place-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("here")).unwrap();
        std::os::unix::fs::symlink("//server/share", dir.join("there")).unwrap();
        std::os::unix::fs::symlink("here", dir.join("near")).unwrap();
        assert!(leads_to_network(&dir.join("there/Tool.app")));
        assert!(!leads_to_network(&dir.join("near/Tool.app")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn junctions_to_local_folders_stay_local() {
        let dir = std::env::temp_dir().join(format!("fuyu-network-place-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("here")).unwrap();
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(dir.join("near")).arg(dir.join("here")).status().unwrap();
        assert!(made.success());
        assert!(std::fs::read_link(dir.join("near")).is_ok(), "a junction is followed");
        assert!(!leads_to_network(&dir.join("near").join("tool.exe")));
        assert!(!leads_to_network(Path::new(&format!(r"\\?\{}", dir.join("near").display()))));
        assert!(leads_to_network(Path::new(r"\\?\UNC\server\share\tool.exe")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

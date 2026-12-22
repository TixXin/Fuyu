use std::path::{Component, Path, PathBuf};

const MAX_LINKS: usize = 40;

pub fn leads_to_network(path: &Path) -> bool {
    follow(path, &system::is_remote, &system::link, &system::shortcut_targets)
}

type Remote<'a> = &'a dyn Fn(&Path) -> bool;
type Link<'a> = &'a dyn Fn(&Path) -> Option<PathBuf>;
type Shortcut<'a> = &'a dyn Fn(&Path) -> Vec<PathBuf>;

fn follow(path: &Path, remote: Remote, link: Link, shortcut: Shortcut) -> bool {
    let mut waiting = vec![path.to_path_buf()];
    for _ in 0..MAX_LINKS {
        let Some(path) = waiting.pop() else { return false };
        if remote(&path) {
            return true;
        }
        match next_targets(&path, remote, link, shortcut) {
            Some(targets) => waiting.extend(targets),
            None => return true,
        }
    }
    !waiting.is_empty()
}

fn within_root(parts: std::path::Components<'_>) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in parts {
        match part {
            Component::CurDir | Component::Prefix(_) | Component::RootDir => {}
            Component::ParentDir => {
                clean.pop();
            }
            Component::Normal(_) => clean.push(part),
        }
    }
    clean
}

fn next_targets(path: &Path, remote: Remote, link: Link, shortcut: Shortcut) -> Option<Vec<PathBuf>> {
    let mut at = PathBuf::new();
    let mut at_root = true;
    let mut parts = path.components();
    while let Some(part) = parts.next() {
        match part {
            Component::CurDir => continue,
            Component::ParentDir => {
                at.pop();
                continue;
            }
            Component::Prefix(_) => {
                at.push(part);
                let mut rest = parts.clone();
                if let Some(Component::RootDir) = rest.next() {
                    at.push(Component::RootDir);
                    parts = rest;
                }
            }
            Component::RootDir => at.push(part),
            Component::Normal(_) => {
                at.push(part);
                at_root = false;
            }
        }
        if remote(&at) {
            return None;
        }
        if let Some(target) = link(&at) {
            let next = if at_root {
                target.join(within_root(parts))
            } else {
                at.pop();
                at.join(target).join(parts.as_path())
            };
            return Some(vec![next]);
        }
    }
    Some(shortcut(&at))
}

#[cfg(windows)]
mod system {
    use std::path::{Component, Path, PathBuf, Prefix};

    use fuyu_platform::win32::drive;

    use super::super::shortcut_file;
    use crate::cc_connect::locate::is_network_path;

    pub fn is_remote(path: &Path) -> bool {
        let Some(Component::Prefix(prefix)) = path.components().next() else { return is_network_path(path) };
        let root = format!(r"{}\", prefix.as_os_str().to_string_lossy());
        match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => drive::substituted(char::from(letter)).is_none() && drive::is_remote(&root),
            Prefix::Verbatim(name) if name.to_string_lossy().to_ascii_lowercase().starts_with("volume{") => drive::is_remote(&root),
            _ => true,
        }
    }

    pub fn link(place: &Path) -> Option<PathBuf> {
        let mut parts = place.components();
        match (parts.next(), parts.next(), parts.next()) {
            (Some(Component::Prefix(prefix)), None | Some(Component::RootDir), None) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => drive::substituted(char::from(letter)),
                _ => None,
            },
            _ => std::fs::read_link(place).ok(),
        }
    }

    pub fn shortcut_targets(path: &Path) -> Vec<PathBuf> {
        let is_shortcut = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("lnk"));
        is_shortcut.then(|| std::fs::read(path).ok()).flatten().map(|bytes| shortcut_file::targets(&bytes)).unwrap_or_default()
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::path::{Path, PathBuf};

    use fuyu_platform::macos::volume::{self, Mount};

    use crate::cc_connect::locate::is_network_path;

    const DATA_VOLUME: &str = "/system/volumes/data";

    pub fn is_remote(path: &Path) -> bool {
        is_network_path(path) || on_remote_mount(path, &volume::mounts())
    }

    fn folded(path: &Path) -> PathBuf {
        let lower = volume::comparable(path);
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
        nearest.map_or(path.is_absolute(), |(_, local)| !local)
    }

    pub fn link(place: &Path) -> Option<PathBuf> {
        std::fs::read_link(place).ok()
    }

    pub fn shortcut_targets(_path: &Path) -> Vec<PathBuf> {
        Vec::new()
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    use std::path::{Path, PathBuf};

    pub fn is_remote(path: &Path) -> bool {
        crate::cc_connect::locate::is_network_path(path)
    }

    pub fn link(place: &Path) -> Option<PathBuf> {
        std::fs::read_link(place).ok()
    }

    pub fn shortcut_targets(_path: &Path) -> Vec<PathBuf> {
        Vec::new()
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
        let shortcut = |path: &Path| target(path).filter(|_| path.extension().is_some()).into_iter().flat_map(|to| [at("apps/own.exe"), to]).collect();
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
        let mounts = [("/", true), ("/System/Volumes/Data", true), ("/Volumes/USB", true), ("/Volumes/Team", false), ("/Volumes/资料", false), ("/Users/me/mnt", false), ("/Users/me/Caf\u{e9}", false), ("/Volumes/Re\u{301}sume\u{301}", true), ("/System/Volumes/Data/home", false)]
            .map(|(at, local)| Mount { at: PathBuf::from(at), local });
        for (path, expected) in [
            ("/Volumes/Team/Tool.app", true),
            ("/volumes/team/Tool.app", true),
            ("/System/Volumes/Data/Volumes/Team/Tool.app", true),
            ("/Volumes/资料/Tool.app", true),
            ("/Users/me/Cafe\u{301}/Tool.app", true),
            ("/Volumes/R\u{e9}sum\u{e9}/Tool.app", false),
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
    fn a_substituted_drive_is_followed_through_the_links_in_its_target() {
        let link = |place: &Path| match place.to_string_lossy().as_ref() {
            "X:" | r"X:\" => Some(PathBuf::from(r"C:\dir\tools")),
            "Y:" | r"Y:\" => Some(PathBuf::from(r"C:\dir\apps")),
            r"C:\dir\tools" => Some(PathBuf::from(r"\\server\share")),
            _ => None,
        };
        let shortcut = |place: &Path| match place.to_string_lossy().as_ref() {
            r"C:\dir\apps\remote.lnk" => vec![PathBuf::from(r"\\server\share\tool.exe")],
            _ => Vec::new(),
        };
        let remote = |path: &Path| path.to_string_lossy().starts_with(r"\\");
        assert!(follow(Path::new(r"X:\tool.exe"), &remote, &link, &shortcut));
        assert!(!follow(Path::new(r"Y:\tool.exe"), &remote, &link, &shortcut));
        let mock_cases = (
            follow(Path::new("X:tool.exe"), &remote, &link, &shortcut),
            follow(Path::new(r"Y:\sub\..\..\remote.lnk"), &remote, &link, &shortcut),
            follow(Path::new(r"Y:sub\..\..\remote.lnk"), &remote, &link, &shortcut),
        );

        let base = std::env::temp_dir().join(format!("fuyu-subst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("parent").join("root");
        std::fs::create_dir_all(&dir).unwrap();
        let mut lnk = vec![0u8; 0x4c + 0x1c];
        lnk[0] = 0x4c;
        lnk[0x14] = 0x02;
        lnk[0x4c..0x50].copy_from_slice(&0x1cu32.to_le_bytes());
        lnk[0x50..0x54].copy_from_slice(&0x1cu32.to_le_bytes());
        lnk[0x54..0x58].copy_from_slice(&0x02u32.to_le_bytes());
        std::fs::write(dir.join("remote.lnk"), &lnk).unwrap();

        let letter = ('G'..='Z').rev().find(|letter| !Path::new(&format!(r"{letter}:\")).exists()).unwrap();
        let subst = |args: &[&str]| std::process::Command::new("subst").args(args).status().unwrap().success();
        assert!(subst(&[&format!("{letter}:"), dir.to_str().unwrap()]));
        let found = super::system::link(Path::new(&format!(r"{letter}:\")));
        let found_bare = super::system::link(Path::new(&format!("{letter}:")));
        let local = leads_to_network(Path::new(&format!(r"{letter}:\tool.exe")));
        let real_clamped = leads_to_network(Path::new(&format!(r"{letter}:\sub\..\..\remote.lnk")));
        let _ = subst(&[&format!("{letter}:"), "/D"]);
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(found.unwrap().components().collect::<PathBuf>(), dir.components().collect::<PathBuf>());
        assert!(!local);
        assert_eq!((mock_cases, found_bare.is_some(), real_clamped), ((true, true, true), true, true));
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

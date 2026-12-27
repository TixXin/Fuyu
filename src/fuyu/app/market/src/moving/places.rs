use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use crate::backup::names;

fn real(path: &Path) -> PathBuf {
    let found = path.ancestors().find_map(|existing| {
        let real = fs::canonicalize(existing).ok()?;
        Some(real.join(path.strip_prefix(existing).ok()?))
    });
    found.unwrap_or_else(|| path.to_owned())
}

pub fn parts(path: &Path) -> Vec<String> {
    let part = |part: Component<'_>| {
        let part = part.as_os_str().to_string_lossy().into_owned();
        if cfg!(any(windows, target_os = "macos")) {
            part.to_lowercase()
        } else {
            part
        }
    };
    real(path).components().map(part).collect()
}

pub fn is_same(left: &Path, right: &Path) -> bool {
    parts(left) == parts(right)
}

pub fn is_inside(inner: &Path, outer: &Path) -> bool {
    parts(inner).starts_with(&parts(outer))
}

pub fn overlap(left: &Path, right: &Path) -> bool {
    is_inside(left, right) || is_inside(right, left)
}

pub fn is_plain(path: &Path) -> bool {
    let odd = |part| matches!(part, Component::CurDir | Component::ParentDir);
    path.is_absolute() && path.to_str().is_some() && !path.components().any(odd)
}

fn is_node_folder(name: &str) -> Option<bool> {
    let (version, target) = name.strip_prefix("node-v")?.split_once('-')?;
    semver::Version::parse(version).ok()?;
    match target {
        "win-x64" | "win-arm64" => Some(true),
        "darwin-x64" | "darwin-arm64" => Some(false),
        _ => None,
    }
}

pub fn takes(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["market" | "update" | "runtime"] => true,
        ["market", "state.json" | "state.last.json"] | ["update", "channel"] => true,
        ["runtime", ".fuyu-node-active.json"] => true,
        ["runtime", folder] => is_node_folder(folder).is_some(),
        ["runtime", folder, ".fuyu-node-v4"] => is_node_folder(folder).is_some(),
        ["runtime", folder, "node.exe"] => is_node_folder(folder) == Some(true),
        ["runtime", folder, "bin"] | ["runtime", folder, "bin", "node"] => is_node_folder(folder) == Some(false),
        [names::FOLDER] | [names::FOLDER, "seen.json"] | [names::FOLDER, "contents", ..] => true,
        [names::FOLDER, "legacy-sources"] | [names::FOLDER, "legacy-sources", "sources.json" | "contents"] => true,
        [names::FOLDER, "legacy-sources", "contents", hash] => {
            hash.len() == 64 && hash.bytes().all(|digit| digit.is_ascii_hexdigit())
        }
        [names::FOLDER, name, ..] => names::is_backup(name),
        _ => names::is_ours(path) || names::is_about_the_computer(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_that_must_come_along_does() {
        for ours in [
            "engine/settings.json",
            "engine/undo.json",
            "engine/plugin-secrets.json",
            "engine/data/native-osd-state.json",
            "backups/contents/ab/abc",
            "backups/legacy-sources/sources.json",
            "backups/legacy-sources/contents/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "backups/20270115T080000123Z-1/manifest.json",
            "sounds/done.wav",
            "runtime/.fuyu-node-active.json",
            "runtime/node-v26.15.1-win-x64/.fuyu-node-v4",
            "runtime/node-v26.15.1-win-x64/node.exe",
            "runtime/node-v26.15.1-darwin-arm64/bin/node",
        ] {
            assert!(takes(ours), "{ours}");
        }
        for other in [
            "photos/a.jpg",
            "home.json",
            "moved.json",
            "fuyu.lock",
            "bin/fuyu.exe",
            "relay.json",
            "logs/fuyu.log",
            "backups/wanted.json",
            "backups/legacy-sources/contents/unrelated",
            "backups/.restoring/new/engine/settings.json",
            "runtime/.fuyu-node.lock",
            "runtime/.fuyu-node-stage/ready/node.exe",
            "runtime/node-v1.0.0/node.exe",
            "runtime/.fuyu-node-0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef.part",
        ] {
            assert!(!takes(other), "{other}");
        }
    }

    #[test]
    fn a_folder_is_known_by_another_name_too() {
        let home = tempfile::tempdir().unwrap();
        let (one, two) = (home.path().join("one"), home.path().join("two"));
        fs::create_dir_all(&one).unwrap();
        assert!(overlap(&one, &one.join("not/there/yet")) && overlap(home.path(), &one));
        assert!(!overlap(&one, &two) && !overlap(&one, &home.path().join("one-more")));
        if cfg!(any(windows, target_os = "macos")) {
            assert!(is_same(&one, &home.path().join("ONE")));
        }
        assert!(!is_plain(Path::new("one")) && !is_plain(&one.join("../two")));
    }
}

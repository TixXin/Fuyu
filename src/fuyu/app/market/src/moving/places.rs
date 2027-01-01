use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use crate::{backup::names, node::NODE, page::PAGE, program::executable};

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

fn is_runtime(path: &[&str]) -> bool {
    [&NODE, &PAGE].into_iter().any(|kind| {
        let Some(name) = path.first() else { return true };
        if path.len() == 1 && *name == kind.active() {
            return true;
        }
        let parts = name.strip_prefix(kind.stem).and_then(|rest| rest.strip_prefix("-v")?.split_once('-'));
        let Some((_, target)) = parts.filter(|(version, target)| semver::Version::parse(version).is_ok() && kind.targets.contains(target)) else { return false };
        let program = executable(kind.stem, target);
        match &path[1..] {
            [] => true,
            [one] if *one == kind.mark() => true,
            inside => program == inside.join("/") || program.split_once('/').is_some_and(|(folder, _)| inside == [folder]),
        }
    })
}

pub fn takes(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["market" | "update"] => true,
        ["market", "state.json" | "state.last.json"] | ["update", "channel"] => true,
        ["runtime", inside @ ..] => is_runtime(inside),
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
            "runtime/node-v26.15.1-darwin-arm64/bin",
            "runtime/.fuyu-page-active.json",
            "runtime/fuyu-page-v0.1.0-win-x64/fuyu-page.exe",
            "runtime/fuyu-page-v0.1.0-darwin-arm64/.fuyu-page-v4",
            "runtime/fuyu-page-v0.1.0-darwin-arm64/bin/fuyu-page",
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
            "runtime/node-v26.15.1-win-x64/other.exe",
            "runtime/node-v26.15.1-win-x64/bin",
            "runtime/fuyu-page-v0.1.0-win-arm64/fuyu-page.exe",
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

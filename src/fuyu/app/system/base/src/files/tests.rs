use std::{fs, path::Path};

use super::*;
use crate::{Code, test_dir::TestDir};

#[cfg(windows)]
fn link_dir(at: &Path, to: &Path) {
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .args([at, to])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

#[cfg(unix)]
fn link_dir(at: &Path, to: &Path) {
    std::os::unix::fs::symlink(to, at).unwrap();
}

#[test]
fn a_path_stays_inside_its_folder_however_it_is_reached() {
    let dir = TestDir::new("files-within");
    let (root, other) = (dir.path().join("root"), dir.path().join("other"));
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("secret"), "x").unwrap();

    let new = within(&root, Path::new("sub/new/file.db")).unwrap();
    assert!(new.ends_with("sub/new/file.db"), "{new:?}");
    fs::write(root.join("sub/kept"), "x").unwrap();
    assert!(within(&root, Path::new("./sub/kept")).is_ok());

    link_dir(&root.join("way-out"), &other);
    fs::hard_link(other.join("secret"), root.join("copy")).unwrap();
    let absolute = other.join("secret").to_string_lossy().into_owned();
    for path in [
        "way-out/secret",
        "way-out/new",
        "copy",
        "../other/secret",
        "",
        absolute.as_str(),
    ] {
        let refused = within(&root, Path::new(path)).unwrap_err();
        assert_eq!(refused.code, Code::Invalid, "{path}");
    }
}

#[test]
fn a_file_is_known_by_what_it_is_not_by_how_it_is_written() {
    let dir = TestDir::new("files-identity");
    let (first, second) = (dir.path().join("a"), dir.path().join("b"));
    fs::write(&first, "x").unwrap();
    fs::write(&second, "x").unwrap();
    let one = identity(&first).unwrap();
    assert!(one.is_same_file(&identity(&dir.path().join("./a")).unwrap()));
    assert!(!one.is_same_file(&identity(&second).unwrap()));
    assert_eq!(one.links, 1);
}

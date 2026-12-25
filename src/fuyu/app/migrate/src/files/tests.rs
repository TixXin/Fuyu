use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use super::write;

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn what_is_written_is_for_this_account_alone() {
    let base = tempfile::tempdir().unwrap();
    let file = base.path().join("made/deeper/kept.json");
    write(&file, b"one").unwrap();
    assert_eq!(mode(&file), 0o600);
    assert_eq!(mode(&base.path().join("made")), 0o700);
    assert_eq!(mode(file.parent().unwrap()), 0o700);
}

#[test]
fn a_link_in_the_way_is_not_written_through_or_replaced() {
    let base = tempfile::tempdir().unwrap();
    let theirs = base.path().join("theirs");
    fs::write(&theirs, "mine").unwrap();
    let file = base.path().join("kept.json");
    symlink(&theirs, &file).unwrap();
    assert!(write(&file, b"other").is_err());
    assert_eq!(fs::read_to_string(&theirs).unwrap(), "mine");
    assert!(fs::symlink_metadata(&file).unwrap().file_type().is_symlink());
}

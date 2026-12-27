use super::*;

#[test]
fn packages_and_original_names_are_not_rewritten_and_invalid_bytes_fail() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};

    let files = ["/Applications/一个 工具.app", r"/Users/a/原\名.tar.gz", "/tmp/é.png"];
    assert_eq!(selected(files.into_iter().map(PathBuf::from).collect(), true).unwrap(), files);
    let invalid = path("a").join(OsString::from_vec(vec![0xff]));
    assert!(selected(vec![path("b"), invalid], true).unwrap_err().is("bad-result"));
}

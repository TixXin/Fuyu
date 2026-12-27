use super::*;

#[test]
fn drive_and_network_paths_cross_intact_and_invalid_utf16_never_becomes_replacement_text() {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};

    let files = [r"c:\图 片\一.png", r"\\nas\照片\二.png", r"\\?\C:\长路径\三", r"\\?\UNC\nas\照片\四"];
    let got = selected(files.into_iter().map(PathBuf::from).collect(), true).unwrap();
    assert_eq!(got, ["c:/图 片/一.png", "//nas/照片/二.png", "C:/长路径/三", "//nas/照片/四"]);
    let invalid = path("a").join(OsString::from_wide(&[0xd800]));
    assert!(selected(vec![path("b"), invalid], true).unwrap_err().is("bad-result"));
}

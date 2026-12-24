use super::*;

#[test]
fn other_names_for_the_plugin_folder_do_not_get_around_the_guard() {
    let folder = tempfile::tempdir().unwrap();
    let data = folder.path().join("plugins").join("one");
    std::fs::create_dir_all(data.join("inner")).unwrap();
    let alias = folder.path().join("alias");
    #[cfg(windows)]
    let linked = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([&alias, &folder.path().join("plugins")])
        .output()
        .is_ok_and(|done| done.status.success());
    #[cfg(not(windows))]
    let linked = std::os::unix::fs::symlink(folder.path().join("plugins"), &alias).is_ok();
    assert!(linked);
    assert!(!may_change(&data, &alias.join("one")));
    assert!(!may_change(&data, &alias.join("ONE")));
    assert!(may_change(&data, &alias.join("one").join("inner")));
    assert!(may_change(&data, &alias));
}

#[cfg(windows)]
mod windows {
    use super::*;

    const DATA: &str = r"D:\plugins\one";

    fn at(path: &str) -> Result<String, u32> {
        resolve(Path::new(DATA), path).map(|place| place.to_string_lossy().into_owned())
    }

    fn own(rest: &str) -> Result<String, u32> {
        Ok(format!("{DATA}\\{rest}"))
    }

    fn full(path: &str) -> Result<String, u32> {
        Ok(path.to_owned())
    }

    #[test]
    fn plain_names_stay_in_the_plugin_folder() {
        for (path, rest) in [
            ("c", "c"),
            ("C", "C"),
            ("d", "d"),
            ("unc", "unc"),
            ("c/a.txt", r"c\a.txt"),
            ("./c", "c"),
            ("a/../c", "c"),
            ("c/", "c"),
            ("c//", "c"),
            ("C/", "C"),
            ("unc/", "unc"),
            ("unc/server/share", r"unc\server\share"),
            ("/c", "c"),
            ("/c/a.txt", r"c\a.txt"),
            ("//server/share", r"server\share"),
            (r"\c", "c"),
            (r"c\a.txt", r"c\a.txt"),
            ("名字 with space.txt", "名字 with space.txt"),
            ("console.txt", "console.txt"),
        ] {
            assert_eq!(at(path), own(rest), "{path}");
        }
        for path in ["", ".", "./", "/", "c/.."] {
            assert_eq!(at(path), full(DATA), "{path}");
        }
    }

    #[test]
    fn leaving_the_plugin_folder_needs_a_full_path() {
        for path in [
            "..",
            "../c",
            "c/../..",
            "a/../../c",
            r"..\c",
            "/..",
            "C:/..",
            "C:/a/../../b",
            r"\\server\share\..",
        ] {
            assert_eq!(at(path), Err(OUTSIDE), "{path}");
        }
    }

    #[test]
    fn full_paths_have_forms_of_their_own() {
        for (path, place) in [
            ("C:/", r"C:\"),
            ("C:\\", r"C:\"),
            ("c:/x", r"C:\x"),
            ("C:/x", r"C:\x"),
            ("C:/x/", r"C:\x"),
            ("C:/a/../x", r"C:\x"),
            (r"C:\x\y", r"C:\x\y"),
            (r"\\?\C:\x", r"C:\x"),
            (r"\\?\C:\", r"C:\"),
            (r"\\server\share\x", r"\\server\share\x"),
            (r"\\?\UNC\server\share\x", r"\\server\share\x"),
            (r"\\server\share", r"\\server\share\"),
            (r"\\127.0.0.1\C$\x", r"\\127.0.0.1\C$\x"),
        ] {
            assert_eq!(at(path), full(place), "{path}");
        }
    }

    #[test]
    fn unclear_forms_are_refused() {
        for path in [
            "C:",
            "c:",
            "C:x",
            "C:..",
            "c/C:/x",
            "./C:/x",
            "/x/C:",
            "a:b",
            "ab:c",
            "x.txt:stream",
            r"\\?\",
            r"\\?\C:",
            r"\\?\C:x",
            r"\\?\Volume{1}\x",
            r"\\?\GLOBALROOT\x",
            r"\\?\c",
            r"\\.\C:\",
            r"\\.\PhysicalDrive0",
            r"\\",
            r"\\server",
            r"\\server\",
            r"\\\server\share",
            r"\\?\UNC\server",
            "...",
            ".. /c",
            "c.",
            "c ",
            "nul",
            "CON",
            "nul.txt",
            "com1",
            "a*",
            "a\0b",
        ] {
            assert!(matches!(at(path), Err(INVAL)), "{path}: {:?}", at(path));
        }
    }

    #[test]
    fn names_below_an_open_folder_never_leave_it() {
        let base = Path::new(r"D:\plugins\one\box");
        assert_eq!(inside(base, "c"), Ok(base.join("c")));
        assert_eq!(inside(base, "."), Ok(base.to_path_buf()));
        for path in ["C:/x", "C:", r"C:\", "..", "a/../.."] {
            assert!(inside(base, path).is_err(), "{path}");
        }
        assert_eq!(
            inside(base, r"\\server\share"),
            Ok(base.join(r"server\share"))
        );
    }

    #[test]
    fn roots_are_never_changed() {
        let change = |path: &str| {
            resolve(Path::new(DATA), path).map(|place| may_change(Path::new(DATA), &place))
        };
        for path in [
            "C:/",
            "C:\\",
            r"\\?\C:\",
            "D:/",
            "D:/plugins",
            "d:/PLUGINS/One",
            ".",
            "",
            "/",
            "c/..",
            r"\\server\share",
            r"\\server\share\",
            "C:/x/..",
        ] {
            assert_eq!(change(path), Ok(false), "{path}");
        }
        for path in [
            "c",
            "C",
            "c/a.txt",
            "C:/x",
            "D:/plugins/one/c",
            "D:/plugins/two",
        ] {
            assert_eq!(change(path), Ok(true), "{path}");
        }
    }
}

#[cfg(not(windows))]
#[test]
fn a_full_path_starts_with_disk() {
    let data = Path::new("/home/one");
    assert_eq!(
        resolve(data, "disk:/Users/a/x"),
        Ok(PathBuf::from("/Users/a/x"))
    );
    assert_eq!(
        resolve(data, "disk:/Users/a/../x"),
        Ok(PathBuf::from("/Users/x"))
    );
    assert_eq!(resolve(data, "disk:/.."), Err(OUTSIDE));
    assert_eq!(
        resolve(data, "Users/a"),
        Ok(PathBuf::from("/home/one/Users/a"))
    );
    assert_eq!(resolve(data, "../b"), Err(OUTSIDE));
}

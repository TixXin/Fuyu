use super::*;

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
    fn network_shares_are_named_in_full_and_never_land_in_the_plugin_folder() {
        for (path, place) in [
            (r"\\server\share\x", r"\\server\share\x"),
            ("//server/share/x/", r"\\server\share\x"),
            (r"/\server\share", r"\\server\share\"),
            (r"\\127.0.0.1\C$\a\..\x", r"\\127.0.0.1\C$\x"),
            (r"\\?\UNC\server\share\x", r"\\server\share\x"),
            (r"\\?\unc\server\share", r"\\server\share\"),
        ] {
            assert_eq!(at(path), full(place), "{path}");
        }
        for path in [r"\\server\share\..\x", r"\\server\..\x"] {
            assert_eq!(at(path), Err(OUTSIDE), "{path}");
        }
        for path in [
            r"\\",
            r"\\server",
            r"\\server\",
            r"\\server\\x",
            r"\\?\unc\server",
            r"\\.\C:\",
            r"\\.\pipe\x",
            r"\\.\PhysicalDrive0",
        ] {
            assert_eq!(at(path), Err(INVAL), "{path}");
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
    assert_eq!(resolve(data, "//server/share"), Err(INVAL));
}

#[cfg(not(windows))]
#[test]
fn native_data_dir_path_maps_back_to_the_plugin_folder() {
    let data = Path::new("/home/one");
    assert_eq!(
        resolve(data, "home/one/a.json"),
        Ok(PathBuf::from("/home/one/a.json"))
    );
    assert_eq!(
        resolve(data, "/home/one/sub/b.json"),
        Ok(PathBuf::from("/home/one/sub/b.json"))
    );
    assert_eq!(resolve(data, "home/one"), Ok(PathBuf::from("/home/one")));
    assert_eq!(resolve(data, "home/one/../secret"), Err(OUTSIDE));
    assert_eq!(
        resolve(data, "home/one2/a.json"),
        Ok(PathBuf::from("/home/one/home/one2/a.json"))
    );
    assert_eq!(
        resolve_own(
            Path::new("/private/var/app/data"),
            Path::new("/var/app/data"),
            "var/app/data/a.json"
        ),
        Ok(PathBuf::from("/private/var/app/data/a.json"))
    );
}

#[test]
fn a_folder_of_someone_else_keeps_the_names_its_system_allows() {
    let base = Path::new("theirs");
    for name in ["con", "notes.", "what?", "a\\b", "say \"hi\""] {
        assert_eq!(as_named(base, name), Ok(base.join(name)), "{name}");
        assert_eq!(
            below(base, name, false).is_ok(),
            !cfg!(windows) || name == "a\\b",
            "{name}"
        );
    }
    assert_eq!(as_named(base, "a/../b/."), Ok(base.join("b")));
    for path in ["..", "a/../.."] {
        assert_eq!(as_named(base, path), Err(OUTSIDE), "{path}");
        assert_eq!(below(base, path, false), Err(OUTSIDE), "{path}");
    }
    assert_eq!(as_named(base, "a\0b"), Err(INVAL));
    assert_eq!(below(base, "con", true), Err(INVAL));
}

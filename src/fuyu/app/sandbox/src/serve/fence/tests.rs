use super::*;

struct Ground {
    folder: tempfile::TempDir,
    data: PathBuf,
    home: PathBuf,
}

fn link(from: &Path, to: &Path) {
    #[cfg(windows)]
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([from, to])
        .output()
        .is_ok_and(|done| done.status.success());
    #[cfg(not(windows))]
    let made = std::os::unix::fs::symlink(to, from).is_ok();
    assert!(made);
}

impl Ground {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("a home with a long name");
        let data = home.join("data").join("one");
        for made in ["data/one/inner", "data/two", "kept"] {
            std::fs::create_dir_all(home.join(made)).unwrap();
        }
        std::fs::write(home.join("data/two/x"), "x").unwrap();
        std::fs::create_dir_all(folder.path().join("lent/inner")).unwrap();
        std::fs::create_dir_all(folder.path().join("other")).unwrap();
        std::fs::write(folder.path().join("other/x"), "x").unwrap();
        Self { folder, data, home }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.folder.path().join(path)
    }

    fn fence(&self, folders: &[&str]) -> Fence {
        let folders: Vec<_> = folders.iter().map(|path| self.at(path)).collect();
        Fence::new(&self.data, &self.home, &folders)
    }
}

const ALL: [Wish; 3] = [Wish::Follow, Wish::Look, Wish::Change];

#[test]
fn only_the_own_folder_and_the_lent_ones_are_open() {
    let ground = Ground::new();
    let fence = ground.fence(&["lent", "missing"]);
    for wish in ALL {
        for open in ["lent/inner", "lent/new.txt", "missing", "missing/x"] {
            assert!(
                fence.pass(&ground.at(open), wish).is_ok(),
                "{open} {wish:?}"
            );
        }
        for own in ["inner", "new.txt", "gone/x"] {
            assert!(fence.pass(&fence.data().join(own), wish).is_ok(), "{own}");
        }
        for closed in ["other", "other/x", "other/new", "gone/x", "missin", ""] {
            assert_eq!(fence.pass(&ground.at(closed), wish), Err(ACCES), "{closed}");
        }
        for closed in ["", "data", "data/two", "data/two/x", "kept", "new"] {
            let place = ground.home.join(closed);
            assert_eq!(fence.pass(&place, wish), Err(ACCES), "{closed}");
        }
    }
    assert!(
        ground
            .fence(&[])
            .pass(&ground.at("lent"), Wish::Look)
            .is_err()
    );
}

#[test]
fn a_lent_folder_and_the_own_one_stay_where_they_are() {
    let ground = Ground::new();
    let fence = ground.fence(&["lent"]);
    for root in [fence.data().to_owned(), ground.at("lent")] {
        assert!(fence.pass(&root, Wish::Follow).is_ok());
        assert_eq!(fence.pass(&root, Wish::Change), Err(ACCES));
    }
}

#[test]
fn a_lent_folder_around_fuyu_does_not_open_fuyu() {
    let ground = Ground::new();
    let fence = ground.fence(&[""]);
    assert!(fence.pass(&ground.at("other/x"), Wish::Change).is_ok());
    assert!(
        fence
            .pass(&fence.data().join("inner"), Wish::Change)
            .is_ok()
    );
    assert!(
        fence
            .pass(&ground.home.join("data/one/inner"), Wish::Follow)
            .is_ok()
    );
    for wish in ALL {
        for closed in ["", "data", "data/two/x", "kept/new"] {
            let place = ground.home.join(closed);
            assert_eq!(fence.pass(&place, wish), Err(ACCES), "{closed} {wish:?}");
        }
    }
    let inside = ground.fence(&["a home with a long name/kept"]);
    assert_eq!(
        inside.pass(&ground.home.join("kept/x"), Wish::Look),
        Err(ACCES)
    );
    let parent = Fence::new(&ground.data, &ground.home.join("kept"), &[ground.at("")]);
    assert_eq!(parent.pass(&ground.home, Wish::Change), Err(ACCES));
}

#[test]
fn links_lead_nowhere_new() {
    let ground = Ground::new();
    let fence = ground.fence(&["lent"]);
    link(&ground.data.join("out"), &ground.at("other"));
    link(&ground.data.join("lent"), &ground.at("lent"));
    link(&ground.at("lent").join("out"), &ground.at("other"));
    link(&ground.at("alias"), &ground.home);
    link(&ground.at("alias of lent"), &ground.at("lent"));
    for path in ["out/x", "out/new", "out", "lent/inner"] {
        let place = fence.data().join(path);
        assert_eq!(fence.pass(&place, Wish::Follow), Err(ACCES), "{path}");
    }
    assert!(fence.pass(&fence.data().join("out"), Wish::Change).is_ok());
    for path in ["lent/out/x", "alias/kept", "alias", "alias/data/two"] {
        assert_eq!(
            fence.pass(&ground.at(path), Wish::Follow),
            Err(ACCES),
            "{path}"
        );
    }
    let through = fence.pass(&ground.at("alias of lent/inner"), Wish::Change);
    assert_eq!(through, Ok(ground.at("lent/inner").canonicalize().unwrap()));
    std::fs::remove_dir(ground.at("other").join("..").join("lent/inner")).unwrap();
    let gone = ground.at("soon gone");
    std::fs::create_dir(&gone).unwrap();
    link(&ground.data.join("dangling"), &gone);
    std::fs::remove_dir(&gone).unwrap();
    let dangling = fence.data().join("dangling");
    assert_eq!(fence.pass(&dangling, Wish::Follow), Err(ACCES));
}

#[cfg(windows)]
#[test]
fn other_spellings_of_a_folder_are_the_same_folder() {
    let ground = Ground::new();
    let fence = ground.fence(&[""]);
    use std::os::windows::process::CommandExt;
    let short = std::process::Command::new("cmd")
        .raw_arg("/c for %A in (.) do @echo %~sA")
        .current_dir(&ground.home)
        .output()
        .unwrap();
    let short = PathBuf::from(String::from_utf8_lossy(&short.stdout).trim());
    let loud = PathBuf::from(ground.home.to_string_lossy().to_uppercase());
    let plain = ground.home.to_string_lossy().into_owned();
    let shared = PathBuf::from(format!(r"\\localhost\{}${}", &plain[..1], &plain[2..]));
    let device = PathBuf::from(format!(r"\\?\{plain}"));
    let same = |path: &PathBuf| path.canonicalize().unwrap() == ground.home.canonicalize().unwrap();
    assert!(same(&short) && same(&loud) && same(&device));
    for home in [short, loud, shared, device] {
        for wish in ALL {
            assert_eq!(fence.pass(&home, wish), Err(ACCES), "{}", home.display());
            let other = home.join("data").join("two");
            assert_eq!(fence.pass(&other, wish), Err(ACCES), "{}", other.display());
        }
    }
}

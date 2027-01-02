use super::*;

struct Ground {
    folder: tempfile::TempDir,
    data: PathBuf,
    home: PathBuf,
    fence: Fence,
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
        std::fs::create_dir_all(folder.path().join("other/inner")).unwrap();
        std::fs::write(folder.path().join("other/x"), "x").unwrap();
        let fence = Fence::new(&data);
        Self {
            folder,
            data,
            home,
            fence,
        }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.folder.path().join(path)
    }
}

const ALL: [Wish; 3] = [Wish::Follow, Wish::Look, Wish::Change];

#[test]
fn every_place_is_open() {
    let ground = Ground::new();
    let fence = &ground.fence;
    for wish in ALL {
        for own in ["inner", "new.txt", "gone/x"] {
            assert!(fence.pass(&fence.data().join(own), wish).is_ok(), "{own}");
        }
        for open in ["other", "other/x", "other/new", "gone/x"] {
            let passed = fence.pass(&ground.at(open), wish);
            assert!(passed.is_ok(), "{open} {wish:?}");
        }
        for open in ["data/two", "data/two/x", "kept", "new"] {
            let passed = fence.pass(&ground.home.join(open), wish);
            assert!(passed.is_ok(), "{open} {wish:?}");
        }
    }
}

#[test]
fn the_own_folder_and_everything_above_it_stay_where_they_are() {
    let ground = Ground::new();
    for above in ground.data.ancestors() {
        assert!(ground.fence.pass(above, Wish::Follow).is_ok());
        assert!(ground.fence.pass(above, Wish::Look).is_ok());
        let changed = ground.fence.pass(above, Wish::Change);
        assert_eq!(changed, Err(ACCES), "{}", above.display());
    }
    let gone = Ground::new();
    std::fs::remove_dir_all(&gone.home).unwrap();
    assert_eq!(gone.fence.pass(gone.fence.data(), Wish::Change), Err(ACCES));
}

#[test]
fn links_in_the_own_folder_are_not_followed_out_of_it() {
    let ground = Ground::new();
    let fence = &ground.fence;
    link(&ground.data.join("out"), &ground.at("other"));
    link(&ground.data.join("in"), &ground.data.join("inner"));
    link(&ground.at("alias"), &ground.at("other"));
    link(&ground.at("alias of home"), &ground.home);
    for path in ["out/x", "out/new", "out"] {
        let place = fence.data().join(path);
        assert_eq!(fence.pass(&place, Wish::Follow), Err(ACCES), "{path}");
    }
    assert!(fence.pass(&fence.data().join("in"), Wish::Follow).is_ok());
    assert!(fence.pass(&fence.data().join("out"), Wish::Change).is_ok());
    let through = fence.pass(&ground.at("alias/inner"), Wish::Change);
    assert_eq!(
        through,
        Ok(ground.at("other/inner").canonicalize().unwrap())
    );
    let above = ground.at("alias of home/data");
    assert_eq!(fence.pass(&above, Wish::Change), Err(ACCES));
    assert!(
        fence
            .pass(&ground.at("alias of home"), Wish::Change)
            .is_ok()
    );
    let gone = ground.at("soon gone");
    std::fs::create_dir(&gone).unwrap();
    link(&ground.data.join("dangling"), &gone);
    std::fs::remove_dir(&gone).unwrap();
    let dangling = fence.data().join("dangling");
    assert_eq!(fence.pass(&dangling, Wish::Follow), Err(ACCES));
}

#[test]
fn a_link_out_of_the_own_folder_is_refused_however_the_folder_was_given() {
    let ground = Ground::new();
    link(&ground.data.join("out"), &ground.at("other"));
    let alias = ground.at("alias of home");
    link(&alias, &ground.home);
    let through = alias.join("data").join("one");
    let fence = Fence::new(&through);
    for (fence, own) in [(&ground.fence, &ground.data), (&fence, &through)] {
        for wish in ALL {
            assert_eq!(fence.pass(&own.join("out/x"), wish), Err(ACCES), "{} {wish:?}", own.display());
            assert!(fence.pass(&own.join("inner/new"), wish).is_ok(), "{} {wish:?}", own.display());
        }
        assert_eq!(fence.pass(own, Wish::Change), Err(ACCES), "{}", own.display());
    }
    assert_eq!(fence.pass(&alias, Wish::Change), Err(ACCES));
}

#[cfg(windows)]
#[test]
fn other_spellings_of_a_folder_are_the_same_folder() {
    let ground = Ground::new();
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
        for above in [home.clone(), home.join("data"), home.join("data/one")] {
            let changed = ground.fence.pass(&above, Wish::Change);
            assert_eq!(changed, Err(ACCES), "{}", above.display());
        }
        for wish in ALL {
            let other = home.join("data").join("two");
            let passed = ground.fence.pass(&other, wish);
            assert!(passed.is_ok(), "{}", other.display());
        }
    }
}

#[cfg(windows)]
#[test]
fn case_and_short_path_variants_cannot_escape_own_folder_links() {
    let ground = Ground::new();
    use std::os::windows::process::CommandExt;
    link(&ground.data.join("out"), &ground.at("other"));
    link(&ground.data.join("inner/out"), &ground.at("other"));
    let into = ground.at("alias of inner");
    link(&into, &ground.data.join("inner"));
    let short = std::process::Command::new("cmd")
        .raw_arg("/c for %A in (.) do @echo %~sA")
        .current_dir(&ground.data)
        .output()
        .unwrap();
    let short = PathBuf::from(String::from_utf8_lossy(&short.stdout).trim());
    let plain = ground.data.to_string_lossy().into_owned();
    let lower = PathBuf::from(plain.to_lowercase());
    let upper = PathBuf::from(plain.to_uppercase());
    let device = PathBuf::from(format!(r"\\?\{plain}"));
    for own in [short, lower, upper, device] {
        for sub in ["out", "out/x", "out/new"] {
            assert_eq!(
                ground.fence.pass(&own.join(sub), Wish::Follow),
                Err(ACCES),
                "{} / {sub}",
                own.display()
            );
        }
    }
    for wish in ALL {
        assert_eq!(ground.fence.pass(&into.join("out/x"), wish), Err(ACCES), "{wish:?}");
        assert!(ground.fence.pass(&into.join("new"), wish).is_ok(), "{wish:?}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn symlinks_and_case_variants_cannot_escape_or_change_own_folder() {
    let ground = Ground::new();
    let fence = &ground.fence;
    link(&ground.data.join("out"), &ground.at("other"));
    for path in ["out", "out/x", "out/new"] {
        assert_eq!(fence.pass(&ground.data.join(path), Wish::Follow), Err(ACCES), "{path}");
    }
    let upper = ground.data.to_string_lossy().to_uppercase();
    let upper_path = PathBuf::from(&upper);
    if upper_path.exists() {
        for path in ["out", "out/x"] {
            assert_eq!(fence.pass(&upper_path.join(path), Wish::Follow), Err(ACCES), "{path}");
        }
        assert_eq!(fence.pass(&upper_path, Wish::Change), Err(ACCES));
        if let Some(parent) = upper_path.parent() {
            assert_eq!(fence.pass(parent, Wish::Change), Err(ACCES));
        }
    }
    let direct = ground.at("direct_alias");
    link(&direct, &ground.data);
    for path in ["out", "out/x", "out/new"] {
        assert_eq!(fence.pass(&direct.join(path), Wish::Follow), Err(ACCES), "{path}");
    }
    assert!(fence.pass(&direct, Wish::Change).is_ok());
    link(&ground.data.join("inner/out"), &ground.at("other"));
    let into = ground.at("alias of inner");
    link(&into, &ground.data.join("inner"));
    for wish in ALL {
        assert_eq!(fence.pass(&into.join("out/x"), wish), Err(ACCES), "{wish:?}");
        assert!(fence.pass(&into.join("new"), wish).is_ok(), "{wish:?}");
    }
    assert!(fence.pass(&into, Wish::Change).is_ok());
    let aliased_fence = Fence::new(&direct);
    let direct_upper = PathBuf::from(direct.to_string_lossy().to_uppercase());
    if direct_upper.exists() {
        for path in ["out", "out/x", "out/new"] {
            assert_eq!(aliased_fence.pass(&direct_upper.join(path), Wish::Follow), Err(ACCES), "{path}");
        }
        assert_eq!(aliased_fence.pass(&direct_upper, Wish::Change), Err(ACCES));
    }
}

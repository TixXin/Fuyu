use launcher::matching::Names;
use launcher::model::{Usage, full_folder, note, on_network, stem, typed_folder};
use launcher::quick::{Item, Target, defaults, is_program, read_old, shift, tidy};
use launcher::scan::is_noise;

fn score(name: &str, query: &str) -> u32 {
    Names::new(name, "Games / Arcade", &[]).score(query)
}

#[test]
fn closer_matches_score_higher() {
    let ordered = [
        score("Visual Studio", "visual studio"),
        score("Visual Studio", "vis"),
        score("Visual Studio", "vs"),
        score("Visual Studio", "stu"),
        score("Visual Studio", "ual st"),
        score("Visual Studio", "arcade"),
    ];
    assert!(ordered.windows(2).all(|pair| pair[0] > pair[1]), "{ordered:?}");
    assert_eq!(score("Visual Studio", "xyz"), 0);
    assert_eq!(score("Visual Studio", "  "), 1);
}

#[test]
fn initials_follow_camel_case_and_separators() {
    for (name, query) in [("PowerPoint", "pp"), ("OBSStudio", "os"), ("7-Zip File Manager", "7zfm"), ("App_Store (beta)", "asb")] {
        assert!(score(name, query) >= 320, "{name} {query}");
    }
    assert!(score("PowerPoint", "wp") == 0);
}

#[test]
fn other_names_and_pinyin_count() {
    let mut names = Names::new("记事本", "", &["notepad".to_owned()]);
    assert!(names.score("note") > 0);
    assert_eq!(names.score("jsb"), 0);
    names.spell("jishiben", "jsb");
    assert!(names.score("jsb") > 0 && names.score("shiben") > 0);
}

#[test]
fn uninstallers_and_readmes_are_noise_but_lookalikes_are_not() {
    for name in ["Uninstall Foo", "卸载 微信", "微信卸载", "Foo Help", "帮助文档", "官方网站", "Read Me", "License", "Foo Uninstall"] {
        assert!(is_noise(name), "{name}");
    }
    for name in ["Geek Uninstaller", "HelpNDoc", "网站助手", "Licensed Tool", "Helper"] {
        assert!(!is_noise(name), "{name}");
    }
}

#[test]
fn network_paths_of_every_spelling_are_known() {
    for path in [r"\\server\share\a.exe", "//server/share/a.exe", r"\\?\UNC\server\share\a.exe", r"\\.\UNC\server\a.exe"] {
        assert!(on_network(path), "{path}");
    }
    for path in [r"C:\a.exe", r"\\?\C:\a.exe", "/Applications/A.app", r"shell:AppsFolder\a!App"] {
        assert!(!on_network(path), "{path}");
    }
}

#[test]
fn folders_may_be_typed_quoted_or_from_home() {
    assert_eq!(typed_folder(r#"  "C:\Tools"  "#), r"C:\Tools");
    assert_eq!(full_folder("~", Some("C:/Users/me")), "C:/Users/me");
    assert_eq!(full_folder(r"~\Tools\", Some("C:/Users/me/")), "C:/Users/me/Tools");
    assert_eq!(full_folder("D:\\", None), "D:/");
    assert_eq!(stem(r"C:\a\Foo.LNK"), "Foo");
    assert_eq!(stem("/Applications/Foo.app/"), "Foo");
}

#[test]
fn the_newest_uses_are_kept() {
    let mut usage = Usage::new();
    for at in 1..=25 {
        note(&mut usage, &format!("C:\\{at}.exe"), at, 20);
    }
    assert_eq!(usage.len(), 20);
    assert!(usage.contains_key("c:/25.exe") && !usage.contains_key("c:/5.exe"));
}

#[test]
fn quick_items_are_tidied_moved_and_read_from_the_old_record() {
    assert_eq!(defaults().len(), 4);
    let app = |path: &str| Item::App { path: path.into(), name: String::new() };
    let many = (0..30).map(|at| app(&format!("C:/{at}.exe")));
    assert_eq!(tidy(many).len(), 16);
    assert_eq!(tidy([app("C:/A.exe"), app(r"c:\a.exe"), app("  ")]).len(), 1);
    let mut items = defaults();
    shift(&mut items, "builtin:terminal", true);
    shift(&mut items, "builtin:terminal", false);
    assert_eq!(items[1], Item::Builtin { builtin: Target::Terminal });
    let old = r#"{"version":1,"items":[{"builtin":"settings"},{"builtin":"nothing"},{"path":"C:/a.exe","name":"A"}]}"#;
    assert_eq!(read_old(old).expect("items").len(), 2);
    assert!(read_old(r#"{"version":2,"items":[]}"#).is_none());
    assert!(read_old("nonsense").is_none());
}

#[test]
fn only_programs_and_store_apps_can_be_added_on_windows() {
    for path in ["C:/a.lnk", r"C:\a.EXE", "//s/h/a.url", r"shell:AppsFolder\a!App"] {
        assert!(is_program(path, "windows"), "{path}");
    }
    for path in ["C:/a.txt", "a.exe", r"shell:AppsFolder\", "/Applications/A.app"] {
        assert!(!is_program(path, "windows"), "{path}");
    }
}

#[test]
fn only_apps_can_be_added_on_a_mac() {
    for path in ["/Applications/A.app", "/Users/me/Applications/B.APP"] {
        assert!(is_program(path, "macos"), "{path}");
    }
    for path in ["C:/a.lnk", r"C:\a.EXE", "//s/h/a.url", r"shell:AppsFolder\a!App", "C:/a.txt", "a.exe", r"shell:AppsFolder\", "A.app", "/a.txt"] {
        assert!(!is_program(path, "macos"), "{path}");
    }
}

use super::*;
use crate::package::excerpt;

#[test]
fn a_mac_app_is_opened_by_the_program_inside_it() {
    let folder = std::env::temp_dir().join(format!("fuyu-dev-app-{}", std::process::id()));
    let app = folder.join("Fuyu.app");
    let programs = app.join("Contents/MacOS");
    std::fs::create_dir_all(&programs).unwrap();
    std::fs::write(programs.join("fuyu-cli"), "").unwrap();
    assert_eq!(program(&app), app);
    for name in ["fuyu-next", "fuyu"] {
        std::fs::write(programs.join(name), "").unwrap();
        assert_eq!(program(&app), programs.join(name));
    }
    let plain = programs.join("fuyu");
    assert_eq!(program(&plain), plain);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn what_the_app_is_told_names_the_package_or_the_plugin_that_did_not_build() {
    let folder = std::env::temp_dir().join(format!("fuyu-dev-test-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let note = folder.join("note.txt");
    let [flag, at] = words(&Outcome::Built(PathBuf::from("out")), &note).unwrap();
    assert_eq!(flag, "--dev-plugin");
    assert!(Path::new(&at).is_absolute() && Path::new(&at).ends_with("out"));
    let said = excerpt(["   Compiling x", "error[E0425]: no `y`", " --> src/lib.rs:3"].map(str::to_owned));
    let [flag, at] = words(&Outcome::Failed { id: "@me/x".into(), said }, &note).unwrap();
    assert_eq!((flag, at), (OsString::from("--dev-failed"), note.clone().into_os_string()));
    assert_eq!(std::fs::read_to_string(&note).unwrap(), "@me/x\nerror[E0425]: no `y`\n --> src/lib.rs:3");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn watching_resumes_after_an_error_and_notices_renames_and_deleted_resources() {
    let dir = std::env::temp_dir().join(format!("fuyu-watch-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::create_dir_all(dir.join("text")).unwrap();
    let cargo = dir.join("Cargo.toml");
    let mut watcher = Watcher::default();
    assert!(watcher.changed(&dir));
    assert!(once(&Options { dir: dir.clone(), ..Options::default() }, None, &mut None, &mut false).is_none());
    assert!(!watcher.changed(&dir));
    std::fs::write(&cargo, "[package]").unwrap();
    assert!(watcher.changed(&dir));
    std::fs::write(&cargo, "[package]\nname = \"test\"").unwrap();
    assert!(watcher.changed(&dir));
    std::fs::write(dir.join("text/en.toml"), "title = \"A\"").unwrap();
    assert!(watcher.changed(&dir));
    std::fs::write(dir.join("assets/old"), "image").unwrap();
    assert!(watcher.changed(&dir));
    std::fs::rename(dir.join("assets/old"), dir.join("assets/new")).unwrap();
    assert!(watcher.changed(&dir));
    std::fs::remove_file(dir.join("assets/new")).unwrap();
    assert!(watcher.changed(&dir));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn failure_keeps_cargo_location_and_disposes_of_notes_on_stop() {
    let detail = explanation("build failed", "error[E0425]: unknown name\n --> src/lib.rs:9:4");
    assert!(detail.contains("E0425") && detail.contains("src/lib.rs:9:4") && detail.contains("still watching"));
    assert!(explanation("can't find crate for core: wasm32-wasip1", "").contains("rustup target add"));
    let note = std::env::temp_dir().join(format!("fuyu-watch-note-{}.txt", std::process::id()));
    let outcome = Outcome::Failed { id: "@me/demo".into(), said: detail };
    let mut delivery = Delivery::default();
    words(&outcome, &note).unwrap();
    delivery.notes.push(note.clone());
    drop(delivery);
    assert!(!note.exists());
}

#[test]
fn dev_notes_when_a_third_party_plugin_uses_a_trial_native_page() {
    let manifest = |id: &str, points: &str| {
        let text = format!(
            "id = \"{id}\"\nversion = \"0.1.0\"\nlicense = \"MIT\"\ntitle = {{ zh = \"板\", en = \"Board\" }}\nsummary = {{ zh = \"说明\", en = \"Summary\" }}\nicon = \"assets/icon.svg\"\ncategories = [\"tools\"]\n{points}"
        );
        toml::from_str::<fuyu_api::Manifest>(&text).unwrap()
    };
    let native = "points = [{ kind = \"plugin-window/v1\", id = \"board\", title = { zh = \"板\", en = \"Board\" }, native_page = \"assets/native-page/main.js\", nsh = \"0.12.0\" }]\n";
    let note = trial_native_page_note(&manifest("@me/board", native)).expect("third-party native_page warning");
    assert!(note.contains("view") && note.contains(".fuyu"));
    assert!(trial_native_page_note(&manifest("@fuyu/board", native)).is_none());
    assert!(trial_native_page_note(&manifest("@me/board", "")).is_none());
}

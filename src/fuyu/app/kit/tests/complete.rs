use std::{fs, path::{Path, PathBuf}};

const SHARED: [&str; 3] = ["popup", "roll", "theme"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn components() -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(root().join("src"))
        .expect("the sources can be listed")
        .map(|entry| entry.expect("the entry can be read"))
        .filter(|entry| entry.path().join("mod.rs").is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !SHARED.contains(&name.as_str()))
        .collect();
    names.sort();
    names
}

#[test]
fn every_component_has_a_type_a_drawing_a_preview_tests_and_a_description() {
    let gallery = root().join("examples/gallery/pages");
    let index = read(&gallery.join("mod.rs"));
    let readme = read(&root().join("README.md"));
    let library = read(&root().join("src/lib.rs"));
    let mut missing = Vec::new();
    for name in components() {
        let source = read(&root().join("src").join(&name).join("mod.rs"));
        let tests = read(&root().join("src").join(&name).join("tests.rs"));
        let checks = [
            ("a public type", source.contains("pub struct ") && library.contains(&format!("pub mod {name};"))),
            ("a drawing", source.contains("impl Render for ") || source.contains("impl RenderOnce for ")),
            ("a preview page", gallery.join(format!("{name}.rs")).is_file() && index.contains(&format!("page(\"{name}\", {name}::states"))),
            ("tests", tests.contains("test]")),
            ("a description in README.md", readme.contains(&format!("| `{name}` |"))),
        ];
        missing.extend(checks.into_iter().filter(|(_, there)| !there).map(|(what, _)| format!("{name} has no {what}")));
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}

#[test]
fn nothing_that_was_here_is_gone() {
    let wanted = ["badge", "button", "calendar_month", "chart", "choice", "code", "context_menu", "diff", "empty", "form", "grid", "icon", "image", "image_viewer", "input", "list", "markdown", "metric", "popover", "preview", "progress", "select", "slider", "stack", "table", "tabs", "text", "textarea", "time_text", "timed_text", "timeline", "toast", "toggle", "waveform"];
    let there = components();
    assert!(wanted.iter().all(|name| there.iter().any(|one| one == name)), "{there:?}");
}

const OWN_PRESS: [&str; 5] = ["desk_card/keys.rs", "reach.rs", "screen_pick/overlays.rs", "strip/mod.rs", "text/mod.rs"];

fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).expect("the sources can be listed") {
        let path = entry.expect("the entry can be read").path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn every_click_is_one_a_screen_reader_can_reach_out_of_sight() {
    let mut found = Vec::new();
    sources(&root().join("src"), &mut found);
    let mut bare = Vec::new();
    for path in found {
        let name = path.strip_prefix(root().join("src")).expect("under src").to_string_lossy().replace('\\', "/");
        let clicks = read(&path).matches(".on_click(").count();
        let allowed = usize::from(OWN_PRESS.contains(&name.as_str()));
        if clicks != allowed && !name.ends_with("tests.rs") {
            bare.push(format!("{name} has {clicks} bare on_click, {allowed} expected: use Reached::on_activate"));
        }
    }
    bare.sort();
    assert!(bare.is_empty(), "{}", bare.join("\n"));
}

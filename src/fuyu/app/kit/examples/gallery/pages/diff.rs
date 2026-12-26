use app_kit::diff::{Diff, DiffRow};
use gpui::{App, Window};

use super::{State, state};

const BEFORE: &str = "use std::path::Path;\n\nconst LIMIT: usize = 20;\n\npub fn keep(path: &Path) -> bool {\n    // 太大的不收\n    size(path) < LIMIT\n}\n\nfn size(path: &Path) -> usize {\n    path.metadata().map_or(0, |found| found.len() as usize)\n}\n\nfn one() {}\nfn two() {}\nfn three() {}\n";
const AFTER: &str = "use std::path::Path;\n\nconst LIMIT: usize = 50;\n\npub fn keep(path: &Path) -> bool {\n    let size = size(path);\n    // 空的也不收\n    size > 0 && size < LIMIT\n}\n\nfn size(path: &Path) -> usize {\n    path.metadata().map_or(0, |found| found.len() as usize)\n}\n\nfn one() {}\nfn two() {}\nfn three() {}\n";

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![
        state("a file", |_, _| Diff::new("file", BEFORE, AFTER).name("src/keep.rs").language("rust")),
        state("four lines at most", |_, _| Diff::new("short", BEFORE, AFTER).language("rust").lines(4)),
        state("ready rows", |_, _| {
            Diff::rows("rows", vec![DiffRow::Same { old: 1204, new: 1210, text: "{".into() }, DiffRow::Removed { old: 1205, text: "  \"open\": false".into() }, DiffRow::Added { new: 1211, text: "  \"open\": true".into() }, DiffRow::Skipped(40)]).language("json")
        }),
        state("only line ends", |_, _| Diff::new("ends", "a\r\nb\r\n", "a\nb\n").name("a.txt")),
        state("the same", |_, _| Diff::new("same", "a", "a")),
    ]
}

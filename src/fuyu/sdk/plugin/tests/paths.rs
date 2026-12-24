use fuyu_plugin::file_path;

#[test]
fn system_paths_become_ones_the_sandbox_opens_and_converting_twice_changes_nothing() {
    for (given, opened) in [
        ("/Users/a/读书.md", "disk:/Users/a/读书.md"),
        (r"C:\Users\a\x.md", "C:/Users/a/x.md"),
        ("notes/a.md", "notes/a.md"),
    ] {
        assert_eq!(file_path(given), opened);
        assert_eq!(file_path(opened), opened);
    }
}

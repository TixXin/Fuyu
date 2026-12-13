#[test]
fn the_file_shelf_has_no_background_in_rust() {
    let catalog = crate::plugin_kernel::builtins::catalog();
    let shelf = catalog.iter().find(|plugin| plugin.id == super::PLUGIN_ID).expect("file-shelf is a built-in plugin");
    assert_eq!(shelf.background.as_deref(), Some(&[][..]));
}

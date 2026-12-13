#[test]
fn a_builtin_plugin_reads_the_same_settings_through_the_host_service() {
    let serve = plugin_base::Serve::registered().unwrap();
    assert!(serve.names().contains(&"settings.background"));
}

#[test]
fn the_kernel_reports_the_version_of_the_app_it_ships_in() {
    assert_eq!(fuyu_kernel::APP_VERSION, env!("CARGO_PKG_VERSION"));
}

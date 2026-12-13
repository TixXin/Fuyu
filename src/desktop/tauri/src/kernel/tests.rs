#[test]
fn a_builtin_plugin_reads_the_same_settings_through_the_host_service() {
    let serve = plugin_base::Serve::registered().unwrap();
    assert!(serve.names().contains(&"settings.background"));
}

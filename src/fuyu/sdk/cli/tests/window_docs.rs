use fuyu_command::docs;

#[test]
fn island_names_lead_to_the_public_contract() {
    let island = docs(Some("island/v1")).unwrap();
    for name in ["island", "Island", "IslandV1", "fuyu_contracts_island::Island", "fuyu_contracts_island::IslandV1", "Messages"] {
        assert_eq!(docs(Some(name)).unwrap(), island, "{name}");
    }
    assert!(island.contains("fuyu_contracts_island::IslandV1"));
    assert!(!island.contains("::protocol") && !island.contains("Messages"));
    assert!(docs(Some("MessagesV1")).unwrap().contains("messages/v1"));
    let point = docs(Some("plugin-window/v1")).unwrap();
    assert!(point.contains("Point::Window") && point.contains("island/v1"));
}

#[test]
fn window_examples_distinguish_rust_requests_from_node_calls() {
    let island = docs(Some("IslandV1")).unwrap();
    for part in [
        "page: String",
        "Open::new()",
        "open_window(OpenWindow)",
        "open_instance(OpenInstance)",
        "instance: Option<String>",
        "update_window(UpdateWindow)",
        "bounds: Option<WindowBounds>",
        "close_window(CloseWindow)",
        "windows(()) -> Vec<WindowInfo>",
        "event window_changed -> WindowInfo",
        "cx.service::<IslandV1>()",
        "OpenWindow::new(",
        "CloseWindow::new(",
        "PageMessage::new(",
        "IslandV1::window_changed()",
        "cx.service(IslandV1)",
        "IslandV1.events.window_changed",
        "open_window({ window: 'doc', instance: 'two' })",
    ] {
        assert!(island.contains(part), "missing {part} in {island}");
    }
    assert!(!island.contains("open_window(OpenInstance)"));
}

mod support;

use fuyu_system_base::timer::TURN_BYTES;
use serde_json::json;
use ssh_hosts::old::{HOSTS_FILE, TUNNELS_FILE, extract_old_settings};
use ssh_hosts::proxy::ProxySource;
use support::{LEGACY_DIR, World, main_surface};

const SAMPLE_HOSTS: &str = include_str!("samples/agent-remote-hosts.json");
const SAMPLE_TUNNELS: &str = include_str!("samples/ssh-tunnels.json");

#[test]
fn imports_legacy_hosts_tunnels_and_proxy_settings_once() {
    let world = World::new();
    world.legacy.set_home(r"C:\Users\ada\.fuyu");
    world.fs.put(
        &format!("{LEGACY_DIR}/{HOSTS_FILE}"),
        SAMPLE_HOSTS.as_bytes().to_vec(),
    );
    world.fs.put(
        &format!("{LEGACY_DIR}/{TUNNELS_FILE}"),
        SAMPLE_TUNNELS.as_bytes().to_vec(),
    );
    let plugins_yml = "- id: todo-ring\n  enabled: true\n- id: ssh-tunnel\n  enabled: true\n  config:\n    localProxy: custom\n    customPort: 8118\n";
    world.fs.put(
        &format!("{LEGACY_DIR}/plugins-v3/plugins.yml"),
        plugins_yml.as_bytes().to_vec(),
    );

    let fake = world.fake().start();
    assert!(fake.plugin().imported);
    assert_eq!(
        fake.plugin().hosts.enabled,
        vec!["zcm6", "ln2", "gpu-box", "v6-node"]
    );
    assert_eq!(fake.plugin().hosts.custom.len(), 3);
    assert_eq!(fake.plugin().tunnels.hosts.len(), 2);
    assert_eq!(
        fake.plugin().tunnels.get("zcm6").map(|item| (item.enabled, item.remote_port)),
        Some((true, 10_089))
    );
    assert_eq!(
        world.legacy.carried().get("localProxy"),
        Some(&json!("custom"))
    );
    assert_eq!(world.legacy.carried().get("customPort"), Some(&json!(8118)));
    assert_eq!(
        fake.plugin().screen.proxy.map(|found| (found.port, found.found)),
        Some((8118, ProxySource::Custom))
    );

    let saved = fake.saved().expect("saved state").clone();
    world.fs.put(
        &format!("{LEGACY_DIR}/{HOSTS_FILE}"),
        br#"{"hosts":["overwritten"]}"#.to_vec(),
    );
    let restarted = world.fake().state(saved).start();
    assert_eq!(
        restarted.plugin().hosts.enabled,
        vec!["zcm6", "ln2", "gpu-box", "v6-node"]
    );
}

#[test]
fn damaged_legacy_files_are_never_overwritten_and_can_retry_after_repair() {
    let world = World::new();
    world.legacy.set_home(LEGACY_DIR);
    let hosts_path = format!("{LEGACY_DIR}/{HOSTS_FILE}");
    let tunnels_path = format!("{LEGACY_DIR}/{TUNNELS_FILE}");
    let damaged_hosts = br#"{"hosts":["zcm6"#;
    world.fs.put(&hosts_path, damaged_hosts.to_vec());

    let page = main_surface();
    let mut fake = world.fake().start();
    assert!(!fake.plugin().imported);
    assert_eq!(
        world.fs.file(&hosts_path).as_deref(),
        Some(&damaged_hosts[..])
    );
    let words = fake.texts(&page).join("\n");
    assert!(words.contains("agent-remote-hosts.json"), "{words}");

    world.fs.put(
        &hosts_path,
        "\u{feff}{\"hosts\":[\"zcm6\"]}".as_bytes().to_vec(),
    );
    let damaged_tunnels = br#"{"hosts":[{"host":"zcm6","enabled":true,"remotePo"#;
    world.fs.put(&tunnels_path, damaged_tunnels.to_vec());

    fake.click(&page, "重新导入旧数据");
    assert!(!fake.plugin().imported);
    assert_eq!(
        world.fs.file(&tunnels_path).as_deref(),
        Some(&damaged_tunnels[..])
    );
    let words = fake.texts(&page).join("\n");
    assert!(words.contains("ssh-tunnels.json"), "{words}");

    world.fs.put(&tunnels_path, b"".to_vec());
    fake.click(&page, "重新导入旧数据");
    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().hosts.enabled, vec!["zcm6"]);
    assert!(fake.plugin().tunnels.hosts.is_empty());
}

#[test]
fn skips_bad_or_duplicate_tunnel_entries_and_extracts_both_yaml_and_json_settings() {
    let world = World::new();
    world.legacy.set_home(LEGACY_DIR);
    world.fs.put(&format!("{LEGACY_DIR}/{HOSTS_FILE}"), b"   ".to_vec());
    let mixed_tunnels = r#"{
      "hosts": [
        { "host": "zcm6", "enabled": true, "remotePort": 10089 },
        { "host": "zcm6", "enabled": false, "remotePort": 10090 },
        { "host": "-bad", "enabled": true, "remotePort": 10089 },
        { "host": "low-port", "enabled": true, "remotePort": 80 },
        { "host": "ln2", "enabled": false, "remotePort": 20089 }
      ]
    }"#;
    world.fs.put(
        &format!("{LEGACY_DIR}/{TUNNELS_FILE}"),
        mixed_tunnels.as_bytes().to_vec(),
    );

    let fake = world.fake().start();
    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().tunnels.names(), vec!["zcm6", "ln2"]);
    assert_eq!(
        fake.plugin().tunnels.get("zcm6").map(|item| item.remote_port),
        Some(10_089)
    );

    let from_switches = extract_old_settings(
        None,
        Some(r#"{"plugins":{"ssh-tunnel":{"enabled":true,"config":{"localProxy":"v2rayn","customPort":10809}}}}"#),
    );
    assert_eq!(from_switches.get("localProxy"), Some(&json!("v2rayn")));
    assert_eq!(from_switches.get("customPort"), Some(&json!(10_809)));

    let from_json_yml = extract_old_settings(
        Some(r#"[{"id":"ssh-tunnel","config":{"localProxy":"clash-verge"}}]"#),
        Some(r#"{"plugins":{"ssh-tunnel":{"config":{"localProxy":"v2rayn","customPort":10809}}}}"#),
    );
    assert_eq!(from_json_yml.get("localProxy"), Some(&json!("clash-verge")));
    assert_eq!(from_json_yml.get("customPort"), Some(&json!(10_809)));
}

#[test]
fn waits_when_legacy_settings_are_incomplete_and_asks_afresh_after_huge_import() {
    let world = World::new();
    world.legacy.set_home(LEGACY_DIR);
    world.legacy.set_incomplete(true);

    let fake = world.fake().start();
    assert!(!fake.plugin().imported);

    world.legacy.set_incomplete(false);
    let mut big_tunnels = String::with_capacity(4_300_000);
    big_tunnels.push_str("{\"hosts\":[");
    for idx in 0..46_000 {
        if idx > 0 {
            big_tunnels.push(',');
        }
        big_tunnels.push_str(&format!(
            "{{\"host\":\"cluster-east-worker-node-{idx:05}\",\"enabled\":false,\"remotePort\":{},\"note\":\"legacy\"}}",
            10_000 + (idx % 50_000)
        ));
    }
    big_tunnels.push_str("]}");
    assert!(big_tunnels.len() > 4 * 1024 * 1024);
    assert!(big_tunnels.len() > TURN_BYTES);
    world.fs.put(
        &format!("{LEGACY_DIR}/{TUNNELS_FILE}"),
        big_tunnels.into_bytes(),
    );

    let fake = world.fake().start();
    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().tunnels.hosts.len(), 32);
    assert!(!world.timer.waits().is_empty());
    assert!(fake.wants_afresh());
}

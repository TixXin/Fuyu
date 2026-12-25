mod support;

use agent_usage::antigravity::server::{lsof_owns, netstat_owns};
use agent_usage::claude::magpie::loopback;
use agent_usage::codex::account;
use agent_usage::codex::local::tail;
use agent_usage::host::{mac_proxy, proxy_url, windows_proxy};
use agent_usage::parse::iso_ms;
use serde_json::json;
use support::{Stage, program};

fn parsed(config: &str) -> Option<serde_json::Value> {
    toml::from_str(config.trim_start_matches('\u{feff}')).ok()
}

fn base_url(config: &str) -> Option<String> {
    account::base_url(parsed(config).as_ref())
}

fn unreadable(config: &str) -> bool {
    parsed(config).is_none()
}

#[test]
fn only_this_computer_counts_as_a_local_gateway() {
    for url in [
        "http://127.0.0.1:8317",
        "https://localhost/",
        "http://[::1]:1/x",
    ] {
        assert!(loopback(url), "{url}");
    }
    for url in [
        "http://127.0.0.1.example.com",
        "http://127.0.0.1@example.com",
        "http://localhost:80@example.com",
        "http://10.0.0.1",
        "ftp://127.0.0.1",
        "http://[::1",
    ] {
        assert!(!loopback(url), "{url}");
    }
}

#[test]
fn the_codex_address_never_sends_the_login_over_plain_http_to_another_computer() {
    let default = "https://chatgpt.com/backend-api";
    for config in [
        "",
        "chatgpt_base_url = \"\"",
        "# chatgpt_base_url = \"http://example.com\"",
        "[profiles.x]\nchatgpt_base_url = \"http://other.example\"",
        "developer_instructions = \"\"\"\nchatgpt_base_url = \"https://evil.example\"\n\"\"\"",
        "\u{feff}model = \"x\"",
    ] {
        assert_eq!(base_url(config).as_deref(), Some(default), "{config}");
    }
    for (config, url) in [
        (
            "chatgpt_base_url = \"https://proxy.example/api/\" # note",
            "https://proxy.example/api",
        ),
        (
            "chatgpt_base_url = 'http://127.0.0.1:9/api'",
            "http://127.0.0.1:9/api",
        ),
        (
            "profile = \"x\"\n[profiles.\"x\"]\nchatgpt_base_url = \"https://own.example\"",
            "https://own.example",
        ),
    ] {
        assert_eq!(base_url(config).as_deref(), Some(url), "{config}");
    }
    for config in [
        "chatgpt_base_url = \"http://example.com/api\"",
        "\"chatgpt_base_url\" = \"http://example.com\"",
        "chatgpt_base_url = \"http://127.0.0.1@example.com\"",
        "chatgpt_base_url = \"ftp://example.com\"",
        "profile = \"x\"\n[profiles.x]\nchatgpt_base_url = \"http://other.example\"",
        "profile = \"x\"\nprofiles.x.chatgpt_base_url = \"http://other.example\"",
        "list = [\n  [\"a\"],\n]\nchatgpt_base_url = \"http://example.com\"",
        "allow = [\n  [\"git\"]\n]\nchatgpt_base_url = \"http://example.com\"",
        "chatgpt_base_url = \"https://chatgpt.com@evil.example\"",
        "chatgpt_base_url = \"https://own.example/api?x=1\"",
        "chatgpt_base_url = \"https:///api\"",
        "chatgpt_base_url = 3",
    ] {
        assert_eq!(base_url(config), None, "{config}");
    }
}

#[test]
fn proxies_are_read_the_way_the_system_prints_them() {
    let many = "    ProxyEnable    REG_DWORD    0x1\r\n    ProxyServer    REG_SZ    http=a:1;https=b:2\r\n";
    assert_eq!(windows_proxy(many).as_deref(), Some("http://b:2"));
    assert_eq!(windows_proxy("    ProxyServer    REG_SZ    a:1\r\n"), None);
    let mac = "<dictionary> {\n  HTTPSEnable : 1\n  HTTPSPort : 7890\n  HTTPSProxy : 127.0.0.1\n}";
    assert_eq!(mac_proxy(mac).as_deref(), Some("http://127.0.0.1:7890"));
    assert_eq!(proxy_url("socks5://a:1"), None);
    assert_eq!(
        proxy_url(" 127.0.0.1:7890/ ").as_deref(),
        Some("http://127.0.0.1:7890")
    );
}

#[test]
fn times_with_offsets_and_fractions_are_read() {
    assert_eq!(iso_ms("2027-01-15T08:00:00Z"), Some(1_800_000_000_000));
    assert_eq!(
        iso_ms("2027-01-15T16:00:00.5+08:00"),
        Some(1_800_000_000_500)
    );
    assert_eq!(iso_ms("soon"), None);
}

#[test]
fn a_cut_session_record_is_skipped_and_a_long_window_is_a_month() {
    let line = json!({ "payload": { "type": "token_count", "rate_limits": { "primary": { "used_percent": 130, "window_minutes": 43200 } } } });
    let text = format!("half of a li\n{line}\nnot json token_count\n");
    let usage = tail(&text, true).expect("usage");
    assert_eq!(
        (usage.models[0].name.as_str(), usage.models[0].used),
        ("month", 100.0)
    );
}

#[test]
fn a_daemon_file_left_by_a_dead_server_is_ignored() {
    let file = |pid: u32, port: u16| {
        json!({ "pid": pid, "httpPort": port, "csrfToken": "FAKE" }).to_string()
    };
    let stage = Stage::new()
        .set("claude", false)
        .set("codex", false)
        .file("C:/home/.gemini/antigravity/daemon/old.json", file(1, 4001))
        .file(
            "C:/home/.gemini/antigravity-cli/daemon/new.json",
            file(2, 4002),
        );
    stage
        .process
        .add_process(program(2, "language_server", &[]));
    stage.process.set_output("cmd", support::printed("SystemRoot=C:\\Windows\r\n"));
    stage.process.set_output("C:/Windows/System32/netstat.exe", support::listening(4002, 2));
    let world = stage.start();
    assert!(!world.urls().is_empty());
    assert!(
        world
            .urls()
            .iter()
            .all(|url| url.starts_with("http://127.0.0.1:4002/")),
        "{:?}",
        world.urls()
    );
}

#[test]
fn only_the_process_of_the_daemon_file_may_listen_on_its_port() {
    let line = |address: &str, pid: u32| format!("  TCP    {address}     0.0.0.0:0      LISTENING       {pid}\r\n");
    assert!(netstat_owns(&line("127.0.0.1:4200", 9), 9, 4200));
    assert!(netstat_owns(&line("0.0.0.0:4200", 9), 9, 4200));
    assert!(!netstat_owns(&line("[::1]:4200", 9), 9, 4200));
    assert!(!netstat_owns(&line("127.0.0.1:4200", 5), 9, 4200));
    assert!(!netstat_owns(&line("127.0.0.1:42000", 9), 9, 4200));
    assert!(!netstat_owns(&(line("127.0.0.1:4200", 9) + &line("0.0.0.0:4200", 5)), 9, 4200));
    assert!(lsof_owns("p9\nn127.0.0.1:4200\n", 9, 4200));
    assert!(!lsof_owns("p9\nn127.0.0.1:4200\np5\nn*:4200\n", 9, 4200));
    assert!(!lsof_owns("p9\nn[::1]:4200\n", 9, 4200));
}

#[test]
fn a_config_that_cannot_be_read_names_no_address_of_its_own() {
    for config in [
        "chatgpt_base_url = https://example.com",
        "chatgpt_base_url = \"https://example.com",
        "profile = \"x\"\nprofile = \"y\"\nchatgpt_base_url = \"https://own.example\"",
    ] {
        assert!(unreadable(config), "{config}");
        assert_eq!(base_url(config).as_deref(), Some("https://chatgpt.com/backend-api"), "{config}");
    }
    assert!(!unreadable(""));
}

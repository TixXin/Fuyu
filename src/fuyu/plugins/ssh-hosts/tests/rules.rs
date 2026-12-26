use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use fuyu_system_base::timer::{FakeTimer, Pace, TURN_BYTES};
use fuyu_system_machine::process::Said;
use serde_json::{Map, Value, json};
use ssh_hosts::hosts::{
    CustomHost, HostBook, HostProblem, MAX_CUSTOM, MAX_ENABLED, SshTarget, format_custom_address,
    is_valid_address, is_valid_alias, is_valid_user, parse_optional_port, validate_custom,
};
use ssh_hosts::proxy::{
    LocalProxy, ProxyChoice, ProxySource, choice_from_map, loopback_port, pick, scutil_http_port,
    v2rayn_config_port, yaml_port,
};
use ssh_hosts::ssh_config::{
    island_config, parse_config_hosts, parse_config_hosts_paced, written_value,
};
use ssh_hosts::tunnel::{
    Heard, HostTunnel, LiveState, MAX_TUNNELS, PortCheckProblem, Story, TunnelBook, TunnelProblem,
    backoff_ms, export_line, hear, parse_remote_port, port_listening, ssh_args,
    ssh_args_with_config,
};

fn block_on<T>(future: impl Future<Output = T>) -> T {
    let mut pinned = pin!(future);
    match pinned
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("expected synchronous completion"),
    }
}

fn map_of(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

#[test]
fn parses_ssh_config_hosts_skipping_wildcards_comments_and_duplicates() {
    let text = "\u{feff}# User SSH config\n\
        Host *\n\
          ServerAliveInterval 15\n\
        Host zcm6 ln2 *.corp.example !prod-*\n\
        Host=\"quoted-box\"   dev_01@east\n\
        Match host bastion\n\
          User jump\n\
        Host zcm6 . .. ... -bad host?1 good.host-2\n";
    assert_eq!(
        parse_config_hosts(text),
        vec!["zcm6", "ln2", "quoted-box", "dev_01@east", "good.host-2"]
    );
}

#[test]
fn large_ssh_config_paces_across_turns() {
    let timer = Arc::new(FakeTimer::default());
    let mut big = String::new();
    for index in 0..4_500 {
        big.push_str(&format!(
            "Host node-{index:04}\n  HostName 10.0.{}.{}\n",
            index / 250,
            index % 250
        ));
    }
    assert!(big.len() > TURN_BYTES);
    let mut pace = Pace::new(Arc::clone(&timer) as _);
    let parsed = block_on(parse_config_hosts_paced(&big, &mut pace));
    assert_eq!(parsed.len(), 4_500);
    assert_eq!(parsed.first().map(String::as_str), Some("node-0000"));
    assert_eq!(parsed.last().map(String::as_str), Some("node-4499"));
    assert!(!timer.waits().is_empty());
}

#[test]
fn validates_aliases_addresses_users_ports_and_dot_only_names() {
    for good in ["zcm6", "dev.example.com", "gpu_1-a", "user@box"] {
        assert!(is_valid_alias(good), "{good}");
    }
    for bad in [
        "",
        ".",
        "..",
        "...",
        "-oProxyCommand=calc",
        "-leading",
        "has space",
        "wild*",
        "quest?",
        "bang!",
        "fe80::1",
        &"a".repeat(65),
    ] {
        assert!(!is_valid_alias(bad), "{bad}");
    }

    assert!(is_valid_address("192.168.1.10"));
    assert!(is_valid_address("2001:db8::1"));
    assert!(!is_valid_address("-oProxyCommand=calc"));
    assert!(!is_valid_address("bad host"));
    assert!(!is_valid_address(&"h".repeat(254)));

    assert!(is_valid_user("ubuntu_01.dev-a"));
    assert!(!is_valid_user("-root"));
    assert!(!is_valid_user("user@host"));
    assert!(!is_valid_user(&"u".repeat(33)));

    assert_eq!(parse_optional_port("  "), Ok(None));
    assert_eq!(parse_optional_port("2222"), Ok(Some(2222)));
    assert_eq!(parse_optional_port("0"), Err(HostProblem::InvalidPort));
    assert_eq!(parse_optional_port("65536"), Err(HostProblem::InvalidPort));
    assert_eq!(parse_optional_port("22a"), Err(HostProblem::InvalidPort));

    let ipv6_without_name = CustomHost {
        name: String::new(),
        user: None,
        host: "2001:db8::9".to_owned(),
        port: Some(2200),
    };
    assert_eq!(
        validate_custom(&ipv6_without_name).unwrap_err().code(),
        "remoteHosts.name"
    );

    let ipv6_named = CustomHost {
        name: "v6-box".to_owned(),
        user: Some("ops".to_owned()),
        host: "2001:db8::9".to_owned(),
        port: Some(2200),
    };
    let checked = validate_custom(&ipv6_named).expect("valid custom ipv6");
    assert_eq!(format_custom_address(&checked), "ops@[2001:db8::9]:2200");
}

#[test]
fn host_book_enforces_limits_replacement_removal_and_targets() {
    let mut book = HostBook::default();
    for idx in 0..MAX_CUSTOM {
        let name = book
            .add_custom(&CustomHost {
                name: format!("custom-{idx}"),
                user: (idx % 2 == 0).then(|| "dev".to_owned()),
                host: format!("10.0.0.{}", idx + 1),
                port: Some(2200 + idx as u16),
            })
            .expect("within custom limit");
        assert_eq!(name, format!("custom-{idx}"));
    }
    assert_eq!(book.custom.len(), MAX_CUSTOM);
    assert_eq!(book.enabled.len(), MAX_ENABLED);

    let overflow = book.add_custom(&CustomHost {
        name: "extra".to_owned(),
        user: None,
        host: "10.0.1.1".to_owned(),
        port: None,
    });
    assert_eq!(overflow, Err(HostProblem::TooManyCustom(MAX_CUSTOM)));

    book.add_custom(&CustomHost {
        name: "custom-0".to_owned(),
        user: Some("alice".to_owned()),
        host: "10.9.9.9".to_owned(),
        port: Some(2222),
    })
    .expect("replacing existing custom host works at capacity");
    assert_eq!(book.custom.len(), MAX_CUSTOM);
    assert_eq!(
        book.target("custom-0"),
        SshTarget {
            destination: "alice@10.9.9.9".to_owned(),
            port: Some(2222),
        }
    );
    assert_eq!(
        book.target("from-ssh-config"),
        SshTarget {
            destination: "from-ssh-config".to_owned(),
            port: None,
        }
    );

    assert_eq!(
        book.toggle_enabled("another-host", true),
        Err(HostProblem::TooManyEnabled(MAX_ENABLED))
    );
    assert!(book.remove_custom("custom-0"));
    assert!(!book.is_enabled("custom-0"));
    assert_eq!(book.enabled.len(), MAX_ENABLED - 1);
}

#[test]
fn island_config_strips_interfering_directives_converts_proxyjump_and_quotes_spaced_paths() {
    let resolved = "\
        user Ada Lovelace\n\
        hostname ln2.internal\n\
        port 22\n\
        identityfile C:\\Users\\Ada Lovelace\\.ssh\\id_ed25519\n\
        identityfile ~/.ssh/id_ed25519\n\
        identityagent \"/Users/ada/Library/Group Containers/2BUA8C4S2C.com.1password/t/agent.sock\"\n\
        pkcs11provider \\\\.\\pipe\\openssh agent\n\
        userknownhostsfile C:\\Users\\Ada Lovelace/.ssh/known_hosts C:\\Users\\Ada Lovelace/.ssh/known_hosts2 /etc/ssh/known_hosts\n\
        globalknownhostsfile __PROGRAMDATA__/ssh/ssh_known_hosts C:/Program Files/OpenSSH/known_hosts\n\
        remoteforward 127.0.0.1:37897 127.0.0.1:7897\n\
        localforward 8000 127.0.0.1:8000\n\
        dynamicforward 1080\n\
        exitonforwardfailure yes\n\
        requesttty force\n\
        controlmaster auto\n\
        controlpath ~/.ssh/cm-%r@%h:%p\n\
        forwardagent yes\n\
        loglevel debug3\n\
        proxyjump gw1,ops@gw2:2222\n";

    let rendered = island_config(resolved, Some(47_830));
    assert!(rendered.contains("  user \"Ada Lovelace\"\n"));
    assert!(rendered.contains("  identityfile \"C:\\Users\\Ada Lovelace\\.ssh\\id_ed25519\"\n"));
    assert!(rendered.contains("  identityfile ~/.ssh/id_ed25519\n"));
    assert!(rendered.contains(
        "  identityagent \"/Users/ada/Library/Group Containers/2BUA8C4S2C.com.1password/t/agent.sock\"\n"
    ));
    assert!(rendered.contains("  pkcs11provider \"\\\\\\\\.\\pipe\\openssh agent\"\n"));
    assert!(rendered.contains(
        "  userknownhostsfile \"C:\\Users\\Ada Lovelace/.ssh/known_hosts\" \"C:\\Users\\Ada Lovelace/.ssh/known_hosts2\" /etc/ssh/known_hosts\n"
    ));
    assert!(rendered.contains(
        "  globalknownhostsfile __PROGRAMDATA__/ssh/ssh_known_hosts \"C:/Program Files/OpenSSH/known_hosts\"\n"
    ));
    assert!(rendered.contains(
        "  proxycommand ssh -o ClearAllForwardings=yes -J gw1 -W %h:%p ssh://ops@gw2:2222\n"
    ));
    for forbidden in [
        "37897",
        "8000",
        "dynamicforward",
        "requesttty",
        "controlmaster",
        "controlpath",
        "forwardagent",
        "debug3",
        "\n  proxyjump ",
    ] {
        assert!(!rendered.contains(forbidden), "unexpected {forbidden} in:\n{rendered}");
    }
    assert!(rendered.ends_with(
        "  remoteforward 127.0.0.1:0 127.0.0.1:47830\n  exitonforwardfailure no\n  loglevel info\n"
    ));
    assert!(!island_config("hostname box\nproxyjump none\n", None).contains("proxycommand"));
    assert_eq!(written_value("hostname", "a b"), "a b");
}

#[test]
fn local_proxy_parsers_and_candidate_picker_follow_rules() {
    assert_eq!(
        choice_from_map(&map_of(json!({ "localProxy": "clash-verge", "customPort": 1 }))),
        Ok(ProxyChoice::ClashVerge)
    );
    assert_eq!(
        choice_from_map(&map_of(json!({ "localProxy": "v2rayn" }))),
        Ok(ProxyChoice::V2rayN)
    );
    assert_eq!(
        choice_from_map(&map_of(json!({ "localProxy": "custom", "customPort": 8118 }))),
        Ok(ProxyChoice::Custom(8118))
    );
    assert_eq!(
        choice_from_map(&map_of(json!({ "localProxy": "custom" }))),
        Ok(ProxyChoice::Custom(7897))
    );
    assert_eq!(choice_from_map(&Map::new()), Ok(ProxyChoice::Auto));
    for bad in [json!(0), json!(65_536), json!(80.5), json!("8118")] {
        assert!(choice_from_map(&map_of(json!({ "localProxy": "custom", "customPort": bad }))).is_err());
    }

    let clash = "# Clash Verge\r\nmode: rule\r\nmixed-port: 7897 # comment\r\ntun:\r\n  mixed-port: 1\r\n";
    assert_eq!(yaml_port(clash, "mixed-port"), Some(7897));
    assert_eq!(yaml_port("verge_mixed_port: '7890'\n", "verge_mixed_port"), Some(7890));
    assert_eq!(yaml_port("  mixed-port: 1\nmixed-port: 0\n", "mixed-port"), None);

    let gui = "\u{feff}{\"Inbound\":[{\"LocalPort\":10809,\"Protocol\":\"socks\"}]}";
    assert_eq!(v2rayn_config_port(gui), Some(10_809));
    assert_eq!(v2rayn_config_port("{\"Inbound\":[]}"), None);

    assert_eq!(loopback_port("127.0.0.1:7897"), Some(7897));
    assert_eq!(loopback_port("http://localhost:10808/"), Some(10_808));
    assert_eq!(
        loopback_port("http=127.0.0.1:7899;https=127.0.0.1:7899;socks=127.0.0.1:7898"),
        Some(7899)
    );
    assert_eq!(loopback_port("socks=127.0.0.1:7898"), None);
    assert_eq!(loopback_port("proxy.corp.example:8080"), None);

    let scutil = "<dictionary> {\n  HTTPEnable : 1\n  HTTPPort : 7890\n  HTTPProxy : 127.0.0.1\n}\n";
    assert_eq!(scutil_http_port(scutil), Some(7890));
    assert_eq!(
        scutil_http_port(&scutil.replace("HTTPEnable : 1", "HTTPEnable : 0")),
        None
    );

    let candidates = [
        (7890, ProxySource::ClashVerge),
        (7890, ProxySource::SystemProxy),
        (7897, ProxySource::ClashVergeDefault),
        (10_808, ProxySource::V2rayNDefault),
    ];
    let mut probed = Vec::new();
    let chosen = pick(
        &candidates,
        |port| {
            probed.push(port);
            port == 10_808
        },
        None,
    );
    assert_eq!(
        chosen,
        LocalProxy {
            port: 10_808,
            found: ProxySource::V2rayNDefault,
            listening: true,
        }
    );
    assert_eq!(probed, [7890, 7897, 10_808]);

    let kept = LocalProxy {
        port: 10_808,
        found: ProxySource::V2rayNDefault,
        listening: true,
    };
    assert_eq!(
        pick(&candidates, |_| false, Some(kept)),
        LocalProxy {
            listening: false,
            ..kept
        }
    );
    let old_custom = LocalProxy {
        port: 8118,
        found: ProxySource::Custom,
        listening: true,
    };
    assert_eq!(pick(&candidates, |_| false, Some(old_custom)).port, 7890);
}

#[test]
fn tunnel_rules_keep_real_exit_reasons_parse_ports_and_cap_backoff() {
    assert_eq!(parse_remote_port(""), Ok(None));
    assert_eq!(parse_remote_port("1024"), Ok(Some(1024)));
    assert_eq!(parse_remote_port("65535"), Ok(Some(65535)));
    for bad in ["0", "80", "1023", "65536", "abc"] {
        assert_eq!(
            parse_remote_port(bad),
            Err(TunnelProblem::InvalidRemotePort),
            "{bad}"
        );
    }

    let mut tunnels = TunnelBook::default();
    tunnels.set(" zcm6 ", true, Some(10_089)).unwrap();
    assert_eq!(
        tunnels.get("zcm6"),
        Some(&HostTunnel {
            host: "zcm6".to_owned(),
            enabled: true,
            remote_port: 10_089,
        })
    );
    assert_eq!(
        tunnels.remote_proxy("zcm6").as_deref(),
        Some("http://127.0.0.1:10089")
    );
    tunnels.set("zcm6", false, Some(10_089)).unwrap();
    assert_eq!(tunnels.remote_proxy("zcm6"), None);
    assert_eq!(tunnels.get("zcm6").map(|item| item.remote_port), Some(10_089));
    tunnels.set("zcm6", false, None).unwrap();
    assert!(tunnels.get("zcm6").is_none());

    for idx in 0..MAX_TUNNELS {
        tunnels
            .set(&format!("host-{idx}"), false, Some(10_000 + idx as u16))
            .unwrap();
    }
    assert_eq!(
        tunnels.set("overflow", false, Some(20_000)),
        Err(TunnelProblem::TooMany(MAX_TUNNELS))
    );

    let joined = ssh_args(10_089, 7897, "zcm6").join(" ");
    assert!(joined.starts_with("-N -T -v "));
    assert!(joined.contains("-o BatchMode=yes"));
    assert!(joined.contains("-o ExitOnForwardFailure=yes"));
    assert!(joined.contains("-o ControlMaster=no -o ControlPath=none"));
    assert!(joined.ends_with("-R 127.0.0.1:10089:127.0.0.1:7897 -- zcm6"));
    let with_conf = ssh_args_with_config(Some("ssh/tunnel-zcm6.conf"), 10_089, 7897, "zcm6");
    assert_eq!(&with_conf[..2], ["-F", "ssh/tunnel-zcm6.conf"]);

    assert_eq!(
        hear("debug1: remote forward success for: listen 127.0.0.1:10089, connect 127.0.0.1:7897"),
        Heard::Up
    );
    assert_eq!(
        hear("Error: remote port forwarding failed for listen port 10089"),
        Heard::PortTaken
    );
    let lines = [
        "OpenSSH_9.5p1",
        "** WARNING: post-quantum kex",
        "Authenticated to example.invalid ([192.0.2.1]:22) using \"publickey\".",
        "debug1: remote forward success for: listen 127.0.0.1:10089, connect 127.0.0.1:7897",
        "Connection to example.invalid closed by remote host.",
        "Transferred: sent 3512, received 3120 bytes, in 61.2 seconds",
        "Bytes per second: sent 57.4, received 51.0",
    ];
    let said = |seq: u64, line: &str| Said { seq, line: line.into(), error: true, ended: None };
    let mut story = Story::default();
    let mut up_at = Vec::new();
    for (seq, line) in (1..).zip(lines) {
        story.hear(&said(seq, line));
        up_at.push(story.up);
    }
    assert_eq!(up_at, [false, false, false, true, true, true, true]);
    let state = story.end(Some(255));
    assert_eq!(
        state,
        LiveState::Failed(
            "ssh exited with 255: Connection to example.invalid closed by remote host.".to_owned()
        )
    );

    let mut late = Story::default();
    late.hear(&said(900, "debug1: channel 0: new"));
    assert!(late.up, "the line that says so was forgotten long ago");
    assert_eq!(late.end(None), LiveState::Failed("ssh was stopped".to_owned()));
    let mut taken = Story::default();
    taken.hear(&said(1, "Error: remote port forwarding failed for listen port 10089"));
    assert_eq!(taken.end(Some(255)), LiveState::PortInUse);

    let netstat = "Proto Recv-Q Send-Q Local Address Foreign Address State\n\
        tcp 0 0 127.0.0.1:37897 0.0.0.0:* LISTEN\n\
        tcp6 0 0 ::1:6010 :::* LISTEN\n";
    assert_eq!(port_listening(netstat, 37_897), Ok(true));
    assert_eq!(port_listening(netstat, 6010), Ok(true));
    assert_eq!(port_listening(netstat, 7897), Ok(false));

    let ss = "State Recv-Q Send-Q Local Address:Port Peer Address:Port\n\
        LISTEN 0 128 127.0.0.1:10089 0.0.0.0:*\n\
        LISTEN 0 128 [::1]:20089 [::]:*\n";
    assert_eq!(port_listening(ss, 10_089), Ok(true));
    assert_eq!(port_listening(ss, 20_089), Ok(true));
    assert_eq!(
        port_listening("FUYU_NO_PORT_TOOL\n", 10_089),
        Err(PortCheckProblem::NoPortTool)
    );

    assert_eq!(
        export_line(10_089),
        "export http_proxy=http://127.0.0.1:10089 https_proxy=http://127.0.0.1:10089 HTTPS_PROXY=http://127.0.0.1:10089"
    );
    let secs: Vec<u64> = (1..=8).map(|count| backoff_ms(count) / 1_000).collect();
    assert_eq!(secs, [5, 10, 20, 40, 80, 120, 120, 120]);
    assert_eq!(backoff_ms(0), 5_000);
    assert_eq!(backoff_ms(u32::MAX), 120_000);
}

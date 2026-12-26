mod support;

use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::{Plugin, Surface};
use fuyu_plugin::api::{Caller, Failure, Frame};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{Control, Node};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_data::fs::{Change, ChangeKind, Changed as FsChanged, FsV1};
use fuyu_system_input::clipboard::{ClipboardV1, Data};
use fuyu_system_machine::process::{Exit, Keep, Kept, Process, ProcessV1, Said};
use serde_json::{Value, json};
use ssh_hosts::{LIST_ID, PROXY_TIMER, SshHosts};
use support::{
    BrokenClipboard, CONFIG_DIR, SSH_CONFIG_PATH, World, answer_process_lists, fail_output,
    main_surface, ok_output, render_in_frame, settings_surface,
};

fn form_texts(node: &Node) -> Vec<String> {
    let mut out = Vec::new();
    if let Node::Form(form) = node {
        for section in &form.sections {
            if !section.title.is_empty() {
                out.push(section.title.clone());
            }
            if !section.hint.is_empty() {
                out.push(section.hint.clone());
            }
            for field in &section.rows {
                out.push(field.title.clone());
                if !field.help.is_empty() {
                    out.push(field.help.clone());
                }
                if !field.disabled.is_empty() {
                    out.push(field.disabled.clone());
                }
                match &field.control {
                    Control::Status { text, .. } => out.push(text.clone()),
                    Control::Button { label } => out.push(label.clone()),
                    Control::Text { value, placeholder } => {
                        if !value.is_empty() {
                            out.push(value.clone());
                        }
                        if !placeholder.is_empty() {
                            out.push(placeholder.clone());
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

fn assert_clean_ui_texts(texts: &[String]) {
    let raw_prefixes = ["page.", "host.", "proxy.", "tunnel.", "notice.", "error."];
    for item in texts {
        for prefix in raw_prefixes {
            assert!(
                !item.starts_with(prefix),
                "untranslated text key {item:?} in {texts:?}"
            );
        }
        assert!(
            !(item.contains('{') && item.contains('}')),
            "unreplaced placeholder in {item:?}"
        );
    }
}

#[test]
fn texts_match_and_both_locales_render_without_missing_keys_or_placeholders() {
    assert_texts(SshHosts::TEXT);

    for locale in LOCALES {
        let empty_world = World::new();
        let page = main_surface();
        let settings = settings_surface();
        let mut empty_fake = empty_world.fake().locale(locale).start();
        empty_fake.audit(&page);
        empty_fake.audit(&settings);

        let world = World::new();
        world.put_ssh_config("Host zcm6 ln2\n");
        world.process.set_port_check(
            "zcm6",
            Ok(ok_output(
                "LISTEN 0 128 127.0.0.1:10089 0.0.0.0:*\n",
                "",
            )),
        );
        let mut fake = world.fake().locale(locale).start();
        fake.show(&page);

        fake.audit(&page);
        fake.audit(&settings);
        assert_clean_ui_texts(&fake.texts(&page));
        let rendered_settings = fake.render(&settings);
        assert_clean_ui_texts(&form_texts(&rendered_settings));

        let open_add = if locale.starts_with("zh") {
            "添加主机"
        } else {
            "Add host"
        };
        fake.click(&page, open_add);
        fake.type_into(&page, "add-host", "-bad");
        let save_label = if locale.starts_with("zh") {
            "保存主机"
        } else {
            "Save host"
        };
        fake.click(&page, save_label);
        fake.audit(&page);
        fake.audit(&settings);
        let err_texts = fake.texts(&page);
        assert_clean_ui_texts(&err_texts);
        if locale.starts_with("zh") {
            assert!(err_texts.iter().any(|line| line.contains("不是有效的主机名或地址")));
        } else {
            assert!(err_texts.iter().any(|line| line.contains("is not a valid host name")));
        }

        fake.type_into(&page, "port:zcm6", "10089");
        let toggle_label = if locale.starts_with("zh") {
            "zcm6 的代理隧道"
        } else {
            "Proxy tunnel for zcm6"
        };
        fake.toggle(&page, toggle_label, true);
        fake.audit(&page);
        fake.audit(&settings);
        assert_clean_ui_texts(&fake.texts(&page));
        let rendered_settings = fake.render(&settings);
        assert_clean_ui_texts(&form_texts(&rendered_settings));

        let yes_label = if locale.starts_with("zh") {
            "仍要开启 · zcm6"
        } else {
            "Set up anyway · zcm6"
        };
        fake.click(&page, yes_label);
        fake.audit(&page);
        fake.audit(&settings);
    }
}

#[test]
fn empty_state_config_watch_custom_host_crud_and_isolated_ssh_config_work() {
    let world = World::new();
    let page = main_surface();
    let mut fake = world.fake().start();
    fake.show(&page);

    let initial = fake.texts(&page).join("\n");
    assert!(initial.contains("还没有 SSH 主机"), "{initial}");

    world.put_ssh_config("Host zcm6\n");
    fake.command("refresh");
    assert_eq!(fake.plugin().all_host_names(), vec!["zcm6"]);

    world.put_ssh_config("Host zcm6 ln2\n");
    fake.emit(
        FsV1::changed(),
        &FsChanged {
            path: "C:/Users/ada/.ssh".to_owned(),
            changes: vec![Change {
                path: SSH_CONFIG_PATH.to_owned(),
                kind: ChangeKind::Modified,
                dir: false,
            }],
            gone: false,
        },
    );
    assert_eq!(fake.plugin().all_host_names(), vec!["zcm6", "ln2"]);

    fake.click(&page, "添加主机");
    fake.type_into(&page, "add-host", "192.0.2.55");
    fake.type_into(&page, "add-port", "2222");
    fake.type_into(&page, "add-user", "ops");
    fake.type_into(&page, "add-name", "prod-box");
    fake.click(&page, "保存主机");

    assert!(fake.plugin().hosts.is_enabled("prod-box"));
    assert!(fake.texts(&page).iter().any(|line| line.contains("ops@192.0.2.55:2222")));

    world.process.set_ssh_g(
        "ops@192.0.2.55",
        Ok(ok_output(
            "user ops\nhostname 192.0.2.55\nport 2222\nidentityfile C:\\Users\\Ada Lovelace\\.ssh\\id_ed25519\nremoteforward 127.0.0.1:9999 127.0.0.1:7897\n",
            "",
        )),
    );
    fake.click(&page, "生成配置 · prod-box");
    let written = world
        .fs
        .file("data/test-plugin/ssh/prod-box.conf")
        .expect("isolated ssh config written");
    let written_text = String::from_utf8(written).unwrap();
    assert!(written_text.contains("identityfile \"C:\\Users\\Ada Lovelace\\.ssh\\id_ed25519\""));
    assert!(!written_text.contains("9999"));

    fake.click(&page, "删除「prod-box」");
    assert_eq!(fake.asking(&page), vec!["确认删除「prod-box」？"]);
    assert!(fake.plugin().hosts.custom_of("prod-box").is_some());
    fake.escape();
    assert!(fake.asking(&page).is_empty());

    fake.click(&page, "删除「prod-box」");
    fake.click(&page, "确认删除「prod-box」？");
    assert!(fake.plugin().hosts.custom_of("prod-box").is_none());
    assert!(!fake.plugin().hosts.is_enabled("prod-box"));
}

#[test]
fn detects_local_proxy_across_clash_v2rayn_macos_scutil_and_handles_clipboard_errors() {
    let world = World::new();
    world.fs.put(
        &format!("{CONFIG_DIR}/io.github.clash-verge-rev.clash-verge-rev/clash-verge.yaml"),
        b"mixed-port: 7892\n".to_vec(),
    );
    let page = main_surface();
    let mut fake = world.fake().start();
    fake.show(&page);
    assert_eq!(fake.plugin().screen.proxy.map(|p| p.port), Some(7892));

    fake.click(&page, "复制代理地址");
    assert_eq!(
        world.clipboard.content().text,
        Some(Data::Inline("127.0.0.1:7892".to_owned()))
    );

    world.process.add_running(
        42,
        "v2rayN.exe",
        Some("D:/Tools/v2rayN/v2rayN.exe"),
    );
    world.fs.put(
        "D:/Tools/v2rayN/guiConfigs/guiNConfig.json",
        br#"{"Inbound":[{"LocalPort":10809}]}"#.to_vec(),
    );
    fake.change_settings(BTreeMap::from([
        ("localProxy".to_owned(), Value::from("v2rayn")),
        ("customPort".to_owned(), Value::from(7897)),
    ]));
    assert_eq!(fake.plugin().screen.proxy.map(|p| p.port), Some(10_809));

    let mac_world = World::new();
    mac_world.process.set_scutil(
        "<dictionary> {\n  HTTPEnable : 1\n  HTTPPort : 7895\n  HTTPProxy : 127.0.0.1\n}\n",
    );
    let mac_fake = mac_world.fake().system("macos").start();
    assert_eq!(mac_fake.plugin().screen.proxy.map(|p| p.port), Some(7895));

    let broken_world = World::new();
    let mut broken_fake = broken_world
        .fake()
        .serve::<ClipboardV1>(Arc::new(BrokenClipboard))
        .start();
    broken_fake.show(&page);
    broken_fake.click(&page, "复制代理地址");
    let words = broken_fake.texts(&page).join("\n");
    assert!(words.contains("写入剪贴板失败"), "{words}");
}

#[test]
fn proxy_timer_stops_when_idle_and_reconnects_tunnels_when_local_proxy_changes() {
    let world = World::new();
    world.put_ssh_config("Host zcm6\n");
    let page = main_surface();
    let mut fake = world.fake().start();

    assert!(!world.timer.set_ids().contains(&PROXY_TIMER.to_owned()));

    fake.show(&page);
    assert!(world.timer.set_ids().contains(&PROXY_TIMER.to_owned()));
    assert_eq!(world.timer.set_for(PROXY_TIMER), Some(15_000));

    fake.hide(&page);
    assert!(!world.timer.set_ids().contains(&PROXY_TIMER.to_owned()));

    fake.show(&page);
    fake.type_into(&page, "port:zcm6", "10089");
    fake.toggle(&page, "zcm6 的代理隧道", true);
    assert!(fake.plugin().tunnels.get("zcm6").unwrap().enabled);

    fake.hide(&page);
    assert!(
        world.timer.set_ids().contains(&PROXY_TIMER.to_owned()),
        "enabled tunnel keeps proxy watch active while hidden"
    );

    let first = world.process.kept.keeps();
    assert_eq!(first.len(), 1);
    world.fs.put(
        &format!("{CONFIG_DIR}/io.github.clash-verge-rev.clash-verge-rev/clash-verge.yaml"),
        b"mixed-port: 7899\n".to_vec(),
    );
    fake.emit(
        TimerV1::due(),
        &Due {
            id: PROXY_TIMER.to_owned(),
            seq: 1,
            due_ms: 15_000,
            fired_ms: 15_000,
            missed: false,
        },
    );
    let keeps = world.process.kept.keeps();
    assert_eq!(keeps.len(), 2);
    assert_eq!(keeps[1].id, first[0].id, "the new one takes the place of the old one");
    assert!(
        keeps[1].args.iter().any(|arg| arg == "127.0.0.1:10089:127.0.0.1:7899"),
        "tunnel reconnected to new local proxy port: {keeps:?}"
    );

    fake.show(&page);
    fake.toggle(&page, "zcm6 的代理隧道", false);
    fake.hide(&page);
    assert!(!world.timer.set_ids().contains(&PROXY_TIMER.to_owned()));
}

#[test]
fn switching_off_during_port_check_stays_off_and_two_questions_stay_independent() {
    let world = World::new();
    world.put_ssh_config("Host zcm6 ln2\n");
    let page = main_surface();
    let mut fake = world.fake_manual_process().start();
    fake.show(&page);
    answer_process_lists(&mut fake);

    fake.type_into(&page, "port:zcm6", "10089");
    fake.toggle(&page, "zcm6 的代理隧道", true);
    let check_call = fake
        .calls()
        .iter()
        .find(|call| call.service == "process/v1" && call.method == "run")
        .expect("port check call in flight")
        .clone();
    assert!(fake.texts(&page).iter().any(|line| line.contains("正在检查服务器上的端口")));

    fake.toggle(&page, "zcm6 的代理隧道", false);
    fake.reply(
        check_call.id,
        &ok_output("State Recv-Q Send-Q Local Address:Port\n", ""),
    );
    assert!(!fake.plugin().tunnels.get("zcm6").unwrap().enabled);
    assert!(
        waiting(&fake, "keep").is_none() && waiting(&fake, "run").is_none(),
        "stale port check must not launch a tunnel after being switched off"
    );

    fake.type_into(&page, "port:ln2", "20089");
    fake.toggle(&page, "zcm6 的代理隧道", true);
    fake.toggle(&page, "ln2 的代理隧道", true);
    let pending: Vec<_> =
        fake.calls().iter().filter(|call| call.method == "run").cloned().collect();
    assert_eq!(pending.len(), 2);

    fake.reply(
        pending[0].id,
        &ok_output("LISTEN 0 128 127.0.0.1:10089 0.0.0.0:*\n", ""),
    );
    fake.reply(
        pending[1].id,
        &ok_output("FUYU_NO_PORT_TOOL\n", ""),
    );

    let words = fake.texts(&page).join("\n");
    assert!(
        words.contains("zcm6 上的端口 10089 已被占用")
            && words.contains("没能检查 ln2 上的端口 20089 是否被占用"),
        "both prompts coexist:\n{words}"
    );

    fake.click(&page, "仍要开启 · zcm6");
    assert!(fake.plugin().tunnels.get("zcm6").unwrap().enabled);
    let after_first = fake.texts(&page).join("\n");
    assert!(
        after_first.contains("没能检查 ln2 上的端口 20089 是否被占用"),
        "confirming zcm6 must not drop ln2's question"
    );

    fake.click(&page, "取消 · ln2");
    assert!(!fake.plugin().tunnels.get("ln2").unwrap().enabled);

    fake.type_into(&page, "port:zcm6", "99");
    assert!(fake.texts(&page).iter().any(|line| line.contains("1024–65535")));
    fake.toggle(&page, "zcm6 的代理隧道", false);
    let saved_zcm6 = fake.plugin().tunnels.get("zcm6").expect("kept port");
    assert!(!saved_zcm6.enabled);
    assert_eq!(saved_zcm6.remote_port, 10_089);
}

#[test]
fn tunnel_failure_keeps_real_reason_backs_off_and_resets_after_stable_minute() {
    let world = World::new();
    world.put_ssh_config("Host zcm6\n");
    world.process.queue_tunnel(
        "zcm6",
        Ok(fail_output(
            255,
            "Authenticated to zcm6 ([192.0.2.1]:22) using \"publickey\".\nConnection reset by peer\nTransferred: sent 800, received 600 bytes, in 2.0 seconds\nBytes per second: sent 400.0, received 300.0\n",
        )),
    );
    world.process.queue_tunnel(
        "zcm6",
        Ok(fail_output(255, "Permission denied (publickey).\n")),
    );

    let page = main_surface();
    let mut fake = world.fake().start();
    fake.show(&page);

    fake.type_into(&page, "port:zcm6", "10089");
    fake.toggle(&page, "zcm6 的代理隧道", true);

    let words = fake.texts(&page).join("\n");
    assert!(words.contains("Connection reset by peer"), "{words}");
    assert!(!words.contains("Transferred"), "{words}");
    assert_eq!(world.timer.set_for("retry:zcm6"), Some(5_000));

    fake.click(&page, "复制 export · zcm6");
    assert_eq!(
        world.clipboard.content().text,
        Some(Data::Inline(
            "export http_proxy=http://127.0.0.1:10089 https_proxy=http://127.0.0.1:10089 HTTPS_PROXY=http://127.0.0.1:10089".to_owned()
        ))
    );

    fake.emit(
        TimerV1::due(),
        &Due {
            id: "retry:zcm6".to_owned(),
            seq: 1,
            due_ms: 5_000,
            fired_ms: 5_000,
            missed: false,
        },
    );
    assert_eq!(world.timer.set_for("retry:zcm6"), Some(10_000));
}

fn open_tunnel(world: &World) -> (Fake<SshHosts>, Surface) {
    world.put_ssh_config("Host zcm6\n");
    let page = main_surface();
    let mut fake = world.fake().start();
    fake.show(&page);
    fake.type_into(&page, "port:zcm6", "10089");
    fake.toggle(&page, "zcm6 的代理隧道", true);
    (fake, page)
}

fn page_says(fake: &mut Fake<SshHosts>, page: &Surface, words: &str) -> bool {
    fake.texts(page).iter().any(|line| line.contains(words))
}

const UP: &str =
    "debug1: remote forward success for: listen 127.0.0.1:10089, connect 127.0.0.1:7897";

#[test]
fn a_tunnel_is_connected_only_once_ssh_says_so_and_then_only_its_end_is_heard() {
    let world = World::new();
    let (mut fake, page) = open_tunnel(&world);
    world.process.set_started(fake.now());
    assert!(page_says(&mut fake, &page, "隧道连接中"));

    let said = world.process.print(1, 1, "debug1: Connecting to zcm6 port 22.");
    fake.emit(ProcessV1::said(), &said);
    assert!(page_says(&mut fake, &page, "隧道连接中"));
    let said = world.process.print(1, 2, UP);
    fake.emit(ProcessV1::said(), &said);
    assert!(page_says(&mut fake, &page, "隧道已连接"));

    let noise = world.process.print(1, 3, "debug1: channel 0: new [127.0.0.1]");
    assert_eq!(fake.emit(ProcessV1::said(), &noise), 0, "each connection would wake the plugin");
    let gone = Exit { pid: 10_001, code: Some(255) };
    assert_eq!(fake.emit(ProcessV1::exit(), &gone), 1);
    for said in [
        world.process.print(1, 4, "Connection closed by remote host."),
        world.process.finish(1, 5, 255),
    ] {
        assert_eq!(fake.emit(ProcessV1::said(), &said), 1);
    }
    assert!(page_says(&mut fake, &page, "Connection closed by remote host."));
    assert_eq!(world.timer.set_for("retry:zcm6"), Some(5_000));
    assert_eq!(fake.emit(ProcessV1::said(), &noise), 0);
}

#[test]
fn a_tunnel_that_was_up_for_a_minute_starts_over_with_a_short_wait() {
    let world = World::new();
    world.process.set_started(0);
    let died = || Ok(fail_output(255, format!("{UP}\nConnection closed by remote host.\n")));
    for _ in 0..3 {
        world.process.queue_tunnel("zcm6", died());
    }
    let (mut fake, _) = open_tunnel(&world);
    let due = Due {
        id: "retry:zcm6".to_owned(),
        seq: 1,
        due_ms: 5_000,
        fired_ms: 5_000,
        missed: false,
    };
    fake.emit(TimerV1::due(), &due);
    assert_eq!(world.timer.set_for("retry:zcm6"), Some(5_000));
    world.process.set_started(u64::MAX);
    fake.emit(TimerV1::due(), &due);
    assert_eq!(world.timer.set_for("retry:zcm6"), Some(10_000));
}

#[test]
fn a_new_instance_goes_on_with_the_tunnels_of_the_one_before() {
    let world = World::new();
    let (mut fake, page) = open_tunnel(&world);
    let said = world.process.print(1, 1, UP);
    fake.emit(ProcessV1::said(), &said);
    let left = Keep { id: "tunnel:gone".into(), program: "ssh".into(), ..Keep::default() };
    drop(world.process.kept.keep(Caller::default(), left));
    let state = fake.stop();
    assert!(world.process.kept.let_go_of().is_empty(), "a restart must not end a tunnel");

    let mut next = world.fake().state(state).start();
    next.show(&page);
    assert!(page_says(&mut next, &page, "隧道已连接"));
    let tunnels = world.process.kept.keeps();
    assert_eq!(tunnels.iter().filter(|keep| keep.id == "tunnel:zcm6").count(), 1);
    assert_eq!(world.process.kept.let_go_of(), ["tunnel:gone"], "nobody wants that one any more");

    next.toggle(&page, "zcm6 的代理隧道", false);
    assert_eq!(world.process.kept.let_go_of(), ["tunnel:gone", "tunnel:zcm6"]);
    let gone = Exit { pid: 10_001, code: None };
    assert_eq!(next.emit(ProcessV1::exit(), &gone), 0);
}

#[test]
fn a_tunnel_switched_off_while_it_starts_is_let_go_of() {
    let world = World::new();
    world.put_ssh_config("Host zcm6\n");
    let page = main_surface();
    let mut fake = world.fake_manual_process().start();
    fake.show(&page);
    answer_process_lists(&mut fake);
    fake.type_into(&page, "port:zcm6", "10089");
    fake.toggle(&page, "zcm6 的代理隧道", true);
    answer(&mut fake, "run", &ok_output("", ""));
    answer(&mut fake, "run", &ok_output("hostname zcm6\nport 22\n", ""));
    let kept = Kept {
        id: "tunnel:zcm6".into(),
        pid: 7,
        run: 1,
        started_ms: 0,
        ended: None,
    };
    let starting = waiting(&fake, "keep").expect("the tunnel starts");
    fake.toggle(&page, "zcm6 的代理隧道", false);
    answer(&mut fake, "let_go", &false);
    fake.reply(starting, &kept);
    answer(&mut fake, "lines", &Vec::<Said>::new());
    assert!(waiting(&fake, "let_go").is_some(), "it would stay without anybody knowing");
}

fn waiting(fake: &Fake<SshHosts>, method: &str) -> Option<u64> {
    fake.calls().iter().find(|call| call.method == method).map(|call| call.id)
}

fn answer(fake: &mut Fake<SshHosts>, method: &str, value: &impl serde::Serialize) {
    let id = waiting(fake, method).unwrap_or_else(|| panic!("no {method}: {:?}", fake.calls()));
    fake.reply(id, value);
}

#[test]
fn narrow_window_and_hundreds_of_hosts_stay_within_view_limits() {
    let world = World::new();
    let mut many = String::from("Host ");
    for idx in 0..250 {
        many.push_str(&format!("host-{idx:03} "));
    }
    many.push('\n');
    world.put_ssh_config(&many);

    let page = main_surface();
    let settings = settings_surface();
    let mut fake = world.fake().start();
    fake.show(&page);

    let _ = fake.render(&page);
    let _ = fake.render(&settings);
    let first_batch = fake.rows(&page, LIST_ID, 0, 40);
    assert_eq!(first_batch.len(), 40);
    assert_eq!(first_batch[0].id, "host-000");
    assert_eq!(first_batch[39].id, "host-039");

    let settings_words = form_texts(&fake.render(&settings)).join("\n");
    assert!(settings_words.contains("共 250 台主机"), "{settings_words}");

    fake.type_into(&page, "search-hosts", "host-199");
    let narrowed_rows = fake.rows(&page, LIST_ID, 0, 10);
    assert_eq!(narrowed_rows.len(), 1);
    assert_eq!(narrowed_rows[0].id, "host-199");

    let state = json!({
        "hosts": {
            "enabled": ["dev-box"],
            "custom": [{ "name": "dev-box", "user": "ada", "host": "192.0.2.9", "port": 22 }]
        },
        "tunnels": {
            "hosts": [{ "host": "dev-box", "enabled": true, "remotePort": 10089 }]
        },
        "imported": true
    });
    let wide_node = render_in_frame(
        Some(&state),
        "zh-CN",
        &page,
        Frame {
            width: 640,
            height: 420,
            dark: true,
        },
    );
    let narrow_node = render_in_frame(
        Some(&state),
        "zh-CN",
        &page,
        Frame {
            width: 300,
            height: 420,
            dark: true,
        },
    );
    assert_ne!(wide_node, narrow_node);
    let Node::Stack(narrow_root) = narrow_node else {
        panic!("expected root stack");
    };
    let Node::Stack(narrow_header) = &narrow_root.children[0] else {
        panic!("expected header stack");
    };
    assert!(narrow_header.children.iter().any(|child| {
        matches!(child, Node::Button(btn) if btn.label.is_empty() && !btn.name.is_empty())
    }));
}

#[test]
fn handles_four_megabyte_ssh_config_and_five_thousand_hosts_within_limits() {
    let world = World::new();
    let filler = "# Managed cluster entry with jump route and host key pinning for internal Bastion\n";
    let mut huge = String::with_capacity(4_300_000);
    for idx in 0..5_200 {
        for _ in 0..10 {
            huge.push_str(filler);
        }
        huge.push_str(&format!(
            "Host node-{idx:04}\n  HostName 10.{}.{}.{}\n  User deploy\n  Port 22\n  IdentityFile ~/.ssh/id_ed25519\n\n",
            (idx / 65_536) % 256,
            (idx / 256) % 256,
            idx % 256
        ));
    }
    assert!(huge.len() > 4 * 1024 * 1024);
    world.put_ssh_config(&huge);

    let page = main_surface();
    let settings = settings_surface();
    let mut fake = world.fake().locale("en").start();
    fake.show(&page);

    assert_eq!(fake.plugin().all_host_names().len(), 5_200);
    assert!(world.timer.waits().len() >= 40);
    fake.audit(&page);
    fake.audit(&settings);

    let max_batch = fake.rows(&page, LIST_ID, 0, 60);
    assert_eq!(max_batch.len(), 60);
    let tail_rows = fake.rows(&page, LIST_ID, 5_150, 5_200);
    assert_eq!(tail_rows.len(), 50);
    assert_eq!(tail_rows[0].id, "node-5150");
    assert_eq!(tail_rows[49].id, "node-5199");
}

#[test]
fn settings_form_supports_adding_toggling_and_filtering_hosts() {
    let world = World::new();
    world.put_ssh_config("Host zcm6\n");
    let settings = settings_surface();
    let mut fake = world.fake().start();
    fake.show(&settings);

    fake.fill(&settings, "add:host", "198.51.100.20");
    fake.fill(&settings, "add:name", "edge-1");
    fake.fill(&settings, "add:save", Value::Null);
    assert!(fake.plugin().hosts.is_enabled("edge-1"));

    fake.fill(&settings, "host:on:zcm6", true);
    assert!(fake.plugin().hosts.is_enabled("zcm6"));

    fake.fill(&settings, "tunnel:port:zcm6", "10089");
    fake.fill(&settings, "tunnel:on:zcm6", true);
    assert!(fake.plugin().tunnels.get("zcm6").unwrap().enabled);

    world.fs.put(SSH_CONFIG_PATH, vec![0xff, 0xfe]);
    let page = main_surface();
    fake.show(&page);
    fake.command("refresh");
    let bad_cfg_words = fake.texts(&page).join("\n");
    assert!(bad_cfg_words.contains("读不出 ~/.ssh/config"), "{bad_cfg_words}");
    world.put_ssh_config("Host zcm6\n");
    fake.click(&page, "重试");
    assert!(!fake.texts(&page).join("\n").contains("读不出 ~/.ssh/config"));

    world.process.set_default_ssh_g(Err(Failure::new("io", "ssh binary missing")));
    fake.click(&page, "生成配置 · zcm6");
    let words = fake.texts(&page).join("\n");
    assert!(words.contains("生成 zcm6 的 SSH 配置失败"), "{words}");
}

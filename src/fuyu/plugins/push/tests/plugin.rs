use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_agents::agents::AgentsV1;
use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::api::{Frame, Inbound, Outbound, read_batch};
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::view::{Node, check};
use fuyu_plugin::{Plugin, Point, Runtime, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::power::{FakePower, PowerV1};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1, Part, Validators};
use push::bark::{BarkError, SECRET_NAME};
use push::old::LEGACY_KEY;
use push::{ONBOARDING_STEP, Push, SETTINGS_PAGE, StatusNote, TEST_BANNER};
use serde_json::{Value, json};

const CARGO: &str = include_str!("../Cargo.toml");
const OLD_SAMPLE: &str = include_str!("samples/old-push.json");

struct World {
    net: Arc<FakeNet>,
    secrets: Arc<FakeSecrets>,
    power: Arc<FakePower>,
    timer: Arc<FakeTimer>,
    legacy: Arc<FakeLegacy>,
}

impl World {
    fn new() -> Self {
        Self {
            net: Arc::new(FakeNet::default()),
            secrets: Arc::new(FakeSecrets::default()),
            power: Arc::new(FakePower::default()),
            timer: Arc::new(FakeTimer::default()),
            legacy: Arc::new(FakeLegacy::default()),
        }
    }

    fn fake(&self) -> Fake<Push> {
        Fake::<Push>::new()
            .manifest(CARGO)
            .serve::<NetV1>(self.net.clone())
            .serve::<SecretsV1>(self.secrets.clone())
            .serve::<PowerV1>(self.power.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<LegacyV1>(self.legacy.clone())
    }
}

fn ok_reply() -> Vec<Chunk> {
    vec![
        Chunk::Head {
            status: 200,
            url: String::new(),
            headers: Vec::new(),
            not_modified: false,
            validators: Validators::default(),
        },
        Chunk::Text { text: r#"{"code":200,"message":"success"}"#.into() },
        Chunk::End { bytes: 33 },
    ]
}

fn session(id: &str, status: Status, unseen: bool) -> Session {
    Session {
        id: id.into(),
        agent: "claudeCode".into(),
        title: format!("task {id}"),
        folder: "/work/demo".into(),
        status,
        unseen,
        updated_ms: 1_800_000_000_000,
        turn_ms: 1,
        ..Session::default()
    }
}

fn settings_surface() -> Surface {
    Surface::new(Point::Settings, SETTINGS_PAGE)
}

fn onboarding_surface() -> Surface {
    Surface::new(Point::Onboarding, ONBOARDING_STEP)
}

fn render_with_frame(plugin_locale: &str, enabled: bool, frame: Frame, surface: Surface) -> Node {
    let mut rt = Runtime::<Push>::default();
    let settings = BTreeMap::from([
        ("enabled".to_owned(), json!(enabled)),
        ("channel".to_owned(), json!("bark")),
        ("awayMinutes".to_owned(), json!(5)),
    ]);
    let start = Inbound::Start(Box::new(fuyu_plugin::api::Start {
        id: 1,
        protocol: fuyu_plugin::api::PROTOCOL,
        settings,
        state: None,
        locale: plugin_locale.to_owned(),
        utc_offset_min: 480,
        data_dir: String::new(),
        system: "windows".to_owned(),
    }));
    let wire = serde_json::to_vec(&[start]).unwrap();
    let _ = rt.turn(read_batch(&wire));

    let render = Inbound::Render { id: 2, surface, frame };
    let wire = serde_json::to_vec(&[render]).unwrap();
    let out = rt.turn(read_batch(&wire));
    let back = serde_json::to_vec(&out).unwrap();
    for msg in read_batch::<Outbound>(&back) {
        if let Ok(Outbound::Done { id: 2, body }) = msg {
            let node: Node = serde_json::from_str(body.get()).unwrap();
            check(&node).expect("rendered tree must pass view checks");
            return node;
        }
    }
    panic!("no render response returned");
}

#[test]
fn texts_match_and_settings_and_onboarding_render_in_zh_en_and_narrow_frames() {
    assert_texts(Push::TEXT);

    for (locale, off_title, key_label) in [
        ("zh-CN", "手机推送尚未开启", "尚未设置设备 Key"),
        ("en", "Phone push is off", "No device key saved yet"),
    ] {
        let w = World::new();
        let mut off = w.fake().locale(locale).start();
        let page = settings_surface();
        let off_texts = off.texts(&page);
        assert!(off_texts.iter().any(|t| t == off_title), "{off_texts:?}");

        let mut on = w.fake().locale(locale).setting("enabled", true).start();
        let on_tree = serde_json::to_string(&on.render(&page)).unwrap();
        assert!(on_tree.contains(key_label), "{on_tree}");

        let onboard = onboarding_surface();
        let onboard_tree = serde_json::to_string(&on.render(&onboard)).unwrap();
        assert!(onboard_tree.contains(key_label), "{onboard_tree}");
    }

    let w = World::new();
    w.secrets.put("test-plugin", SECRET_NAME, "macKey123");
    let mut mac = w.fake().locale("zh-CN").system("macos").setting("enabled", true).start();
    let mac_tree = serde_json::to_string(&mac.render(&settings_surface())).unwrap();
    assert!(mac_tree.contains("已保存在钥匙串里"), "{mac_tree}");

    let narrow = Frame { width: 280, height: 320, dark: true };
    let wide = Frame { width: 640, height: 420, dark: false };
    for locale in ["zh-CN", "en"] {
        for frame in [narrow, wide] {
            let s_off = render_with_frame(locale, false, frame, settings_surface());
            let s_on = render_with_frame(locale, true, frame, settings_surface());
            let ob = render_with_frame(locale, true, frame, onboarding_surface());
            assert!(serde_json::to_string(&s_off).unwrap().len() < 32_768);
            assert!(serde_json::to_string(&s_on).unwrap().len() < 32_768);
            assert!(serde_json::to_string(&ob).unwrap().len() < 32_768);
        }
    }
    let narrow_ob = serde_json::to_string(&render_with_frame("zh-CN", true, narrow, onboarding_surface())).unwrap();
    assert!(narrow_ob.contains("离开电脑时把 AI 提醒经 Bark 推到手机。"), "{narrow_ob}");
}

#[test]
fn key_save_clear_validation_and_command_banner_work() {
    let w = World::new();
    let mut fake = w.fake().setting("enabled", true).start();
    let page = settings_surface();
    assert!(!fake.plugin().has_bark_key);

    fake.fill(&page, "key", json!("bad key with space"));
    assert_eq!(fake.plugin().status, Some(StatusNote::Error(BarkError::Key)));
    assert!(!fake.plugin().has_bark_key);

    fake.fill(&page, "key", json!("https://api.day.app/myKey_42/test"));
    assert_eq!(fake.plugin().status, Some(StatusNote::KeySaved));
    assert!(fake.plugin().has_bark_key);

    w.net.answer(ok_reply());
    fake.command("test");
    assert_eq!(fake.banner(TEST_BANNER).unwrap().title, "已发送，看看手机。");

    fake.fill(&page, "clear", Value::Null);
    assert_eq!(fake.plugin().status, Some(StatusNote::KeyCleared));
    assert!(!fake.plugin().has_bark_key);

    fake.command("test");
    assert_eq!(fake.plugin().status, Some(StatusNote::Error(BarkError::NoKey)));
    assert_eq!(fake.banner(TEST_BANNER).unwrap().title, "还没有填 Bark 设备 Key。");
}

#[test]
fn invalid_server_and_chat_unavailable_show_clear_states() {
    let w = World::new();
    let mut bad_server = w.fake().setting("enabled", true).setting("server", "ftp://bad").start();
    let tree = serde_json::to_string(&bad_server.render(&settings_surface())).unwrap();
    assert!(tree.contains("Bark 服务器地址要以 https:// 或 http:// 开头。"), "{tree}");

    let mut chat = w
        .fake()
        .setting("enabled", true)
        .setting("channel", "ccConnect")
        .setting("titleOnly", true)
        .start();
    let chat_tree = serde_json::to_string(&chat.render(&settings_surface())).unwrap();
    assert!(chat_tree.contains("push.channel/v1"), "{chat_tree}");
    assert!(chat_tree.contains("只推标题"), "{chat_tree}");
    chat.command("test");
    assert_eq!(chat.plugin().status, Some(StatusNote::ChatUnavailable));
    assert_eq!(chat.banner(TEST_BANNER).unwrap().title, "cc-connect 聊天通道尚未就绪。");
}

#[test]
fn queue_waits_for_lock_drops_seen_or_moved_and_sends_newest_three_once() {
    let w = World::new();
    w.secrets.put("test-plugin", SECRET_NAME, "k123");
    let mut fake = w.fake().setting("enabled", true).setting("awayMinutes", 5).start();

    let baseline = vec![session("old", Status::Waiting, true)];
    fake.emit(AgentsV1::sessions(), &baseline);
    assert_eq!(fake.plugin().queued_count(), 0);
    assert!(w.net.asked().is_empty());

    let mut working = session("s1", Status::Working, true);
    fake.emit(AgentsV1::sessions(), &vec![baseline[0].clone(), working.clone()]);
    assert_eq!(fake.plugin().queued_count(), 0);

    working.status = Status::Waiting;
    let mut s2 = session("s2", Status::Done, true);
    let mut s3 = session("s3", Status::Failed, true);
    s3.title = "token=secret_abc fix".into();
    let s4 = session("s4", Status::Done, true);
    let s5 = session("s5", Status::Waiting, true);
    fake.emit(
        AgentsV1::sessions(),
        &vec![baseline[0].clone(), working.clone(), s2.clone(), s3.clone(), s4.clone(), s5.clone()],
    );
    assert_eq!(fake.plugin().queued_count(), 5);
    assert!(w.net.asked().is_empty());
    assert!(w.timer.set_ids().contains(&"flush".to_owned()));

    working.status = Status::Working;
    s2.unseen = false;
    fake.emit(
        AgentsV1::sessions(),
        &vec![baseline[0].clone(), working, s2, s3.clone(), s4.clone(), s5.clone()],
    );
    assert_eq!(fake.plugin().queued_count(), 3);

    for _ in 0..3 {
        w.net.answer(ok_reply());
    }
    w.power.set_locked(true);
    fake.emit(PowerV1::lock(), &());

    let asked = w.net.asked();
    assert_eq!(asked.len(), 3);
    assert_eq!(fake.plugin().queued_count(), 0);
    assert!(!w.timer.set_ids().contains(&"flush".to_owned()));

    let Part::Text { text } = &asked[0].body[0] else { panic!("expected text") };
    let payload: Value = serde_json::from_str(text).unwrap();
    assert_eq!(payload["title"], "token=[REDACTED] fix");
    assert_eq!(payload["body"], "Claude Code 出错了");
    assert!(!text.contains("secret_abc"));

    fake.emit(PowerV1::lock(), &());
    assert_eq!(w.net.asked().len(), 3);
}

#[test]
fn away_zero_pushes_immediately_and_disabling_clears_queue_and_respects_filters() {
    let w = World::new();
    w.secrets.put("test-plugin", SECRET_NAME, "k123");
    let mut fake = w
        .fake()
        .setting("enabled", true)
        .setting("awayMinutes", 5)
        .setting("eventCompleted", false)
        .start();

    fake.emit(AgentsV1::sessions(), &Vec::<Session>::new());
    let done = session("done1", Status::Done, true);
    let active = session("w1", Status::Waiting, true);
    fake.emit(AgentsV1::sessions(), &vec![done, active.clone()]);
    assert_eq!(fake.plugin().queued_count(), 1);

    fake.change_settings(BTreeMap::from([("enabled".into(), json!(false))]));
    assert_eq!(fake.plugin().queued_count(), 0);

    fake.change_settings(BTreeMap::from([
        ("enabled".into(), json!(true)),
        ("awayMinutes".into(), json!(0)),
        ("mutedHosts".into(), json!([""])),
    ]));
    let muted_fail = session("m1", Status::Failed, true);
    fake.emit(AgentsV1::sessions(), &vec![active.clone(), muted_fail]);
    assert!(w.net.asked().is_empty());

    fake.change_settings(BTreeMap::from([("mutedHosts".into(), json!([]))]));
    w.net.answer(ok_reply());
    let fresh = session("f1", Status::Failed, true);
    fake.emit(AgentsV1::sessions(), &vec![active, fresh]);
    assert_eq!(w.net.asked().len(), 1);
    assert_eq!(fake.plugin().queued_count(), 0);
}

#[test]
fn timer_flush_rechecks_power_lock_fresh() {
    let w = World::new();
    w.secrets.put("test-plugin", SECRET_NAME, "k123");
    let mut fake = w.fake().setting("enabled", true).setting("awayMinutes", 5).start();
    fake.emit(AgentsV1::sessions(), &Vec::<Session>::new());
    fake.emit(AgentsV1::sessions(), &vec![session("a", Status::Waiting, true)]);
    assert_eq!(fake.plugin().queued_count(), 1);
    assert!(w.net.asked().is_empty());

    w.power.set_locked(true);
    w.net.answer(ok_reply());
    fake.emit(
        TimerV1::due(),
        &Due { id: "flush".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false },
    );
    assert_eq!(w.net.asked().len(), 1);
    assert_eq!(fake.plugin().queued_count(), 0);
}

#[test]
fn legacy_import_carries_settings_routes_and_secret_and_retries_when_incomplete() {
    let w = World::new();
    w.legacy.put(LEGACY_KEY, OLD_SAMPLE);
    w.legacy.put_secret("test-plugin", SECRET_NAME);
    w.legacy.set_incomplete(true);

    let mut first = w.fake().start();
    assert!(!first.plugin().imported);
    assert!(first.plugin().secrets_imported);
    let saved = first.stop();

    w.legacy.set_incomplete(false);
    w.secrets.put("test-plugin", SECRET_NAME, "adoptedKey");
    let mut second = w.fake().state(saved).setting("enabled", true).setting("channel", "ccConnect").start();
    assert!(second.plugin().imported);
    assert!(second.plugin().has_bark_key);
    assert_eq!(second.plugin().cc_connect.len(), 3);
    let carried = w.legacy.carried();
    assert_eq!(carried.get("enabled"), Some(&json!(true)));
    assert_eq!(carried.get("channel"), Some(&json!("ccConnect")));
    assert_eq!(carried.get("server"), Some(&json!("https://bark.example.com/")));
    assert_eq!(carried.get("awayMinutes"), Some(&json!(2)));
    assert_eq!(carried.get("titleOnly"), Some(&json!(true)));
    assert_eq!(carried.get("eventCompleted"), Some(&json!(false)));
    assert_eq!(carried.get("mutedHosts"), Some(&json!(["lab-box"])));

    let tree = serde_json::to_string(&second.render(&settings_surface())).unwrap();
    assert!(tree.contains("3 台电脑，共 3 个聊天"), "{tree}");
}

#[test]
fn large_session_batch_and_large_legacy_payload_stay_bounded() {
    let w = World::new();
    let mut big_hosts = serde_json::Map::new();
    for h in 0..80 {
        let mut chats = Vec::new();
        for c in 0..40 {
            chats.push(json!({
                "project": format!("proj-{h}-{c}-{}", "p".repeat(40)),
                "key": format!("telegram:{h}:{c}"),
                "agent": "claudecode"
            }));
        }
        big_hosts.insert(format!("host-{h}"), json!({ "chats": chats, "viaLocal": false }));
    }
    let big_json = json!({ "enabled": true, "ccConnect": big_hosts }).to_string();
    assert!(big_json.len() > 131_072);
    w.legacy.put(LEGACY_KEY, &big_json);
    w.secrets.put("test-plugin", SECRET_NAME, "k123");

    let mut fake = w.fake().setting("enabled", true).setting("awayMinutes", 5).start();
    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().cc_connect.len(), 20);
    assert!(fake.plugin().cc_connect.values().all(|h| h.chats.len() == 20));
    assert!(!w.timer.waits().is_empty(), "large legacy JSON should pace via timer.wait");

    fake.emit(AgentsV1::sessions(), &Vec::<Session>::new());
    let many: Vec<Session> = (0..600)
        .map(|i| {
            let mut s = session(&format!("s{i}"), Status::Done, true);
            s.updated_ms = 1_800_000_000_000 + i as u64;
            s
        })
        .collect();
    fake.emit(AgentsV1::sessions(), &many);
    assert_eq!(fake.plugin().queued_count(), push::queue::MAX_QUEUED);

    for _ in 0..3 {
        w.net.answer(ok_reply());
    }
    w.power.set_locked(true);
    fake.emit(PowerV1::lock(), &());
    let asked = w.net.asked();
    assert_eq!(asked.len(), 3);
    let titles: Vec<String> = asked
        .iter()
        .map(|req| {
            let Part::Text { text } = &req.body[0] else { panic!("expected text") };
            let parsed: Value = serde_json::from_str(text).unwrap();
            parsed["title"].as_str().unwrap().to_owned()
        })
        .collect();
    assert_eq!(titles, ["task s597", "task s598", "task s599"]);
    assert_eq!(fake.plugin().queued_count(), 0);
}

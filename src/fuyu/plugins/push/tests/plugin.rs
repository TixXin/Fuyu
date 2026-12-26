use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_agents::agents::AgentsV1;
use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::api::{Frame, Inbound, Outbound, Setting, is_wanted, read_batch};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{Node, check};
use fuyu_plugin::{Plugin, Point, Runtime, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::power::{FakePower, Locked, PowerV1};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1, Part, Validators};
use push::bark::{BarkError, SECRET_NAME};
use push::old::LEGACY_KEY;
use push::{ONBOARDING_STEP, Push, SETTINGS_PAGE, StatusNote, TEST_BANNER};
use serde_json::{Value, json};

const CARGO: &str = include_str!("../Cargo.toml");
const OLD_SAMPLE: &str = include_str!("samples/old-push.json");
const FIXED_NOW_MS: u64 = 1_800_000_000_000;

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
            .at(FIXED_NOW_MS)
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
        listed: true,
        unseen,
        updated_ms: FIXED_NOW_MS,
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

fn banner_surface() -> Surface {
    Surface::new(Point::Banner, TEST_BANNER)
}

fn pushed_titles(net: &FakeNet) -> Vec<String> {
    net.asked()
        .into_iter()
        .map(|req| {
            let Part::Text { text } = &req.body[0] else { panic!("expected text") };
            let parsed: Value = serde_json::from_str(text).unwrap();
            parsed["title"].as_str().unwrap().to_owned()
        })
        .collect()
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
        memory: None,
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
fn manifest_show_if_hides_subordinate_settings_when_disabled_and_by_channel() {
    let parsed: Value = toml_settings_from_cargo();
    let settings: Vec<Setting> = serde_json::from_value(parsed).unwrap();

    let when_off = |s: &Setting| s.default.clone();
    assert!(is_wanted(&settings, "enabled", &when_off));
    for sub in [
        "channel",
        "server",
        "awayMinutes",
        "eventWaiting",
        "eventCompleted",
        "eventFailed",
        "eventQuotaLow",
        "eventQuotaReset",
        "eventOfficialReset",
        "titleOnly",
        "mutedHosts",
    ] {
        assert!(!is_wanted(&settings, sub, &when_off), "{sub} must be hidden when enabled=false");
    }

    let when_bark = |s: &Setting| match s.key.as_str() {
        "enabled" => json!(true),
        "channel" => json!("bark"),
        _ => s.default.clone(),
    };
    assert!(is_wanted(&settings, "server", &when_bark));
    assert!(!is_wanted(&settings, "titleOnly", &when_bark));

    let when_chat = |s: &Setting| match s.key.as_str() {
        "enabled" => json!(true),
        "channel" => json!("ccConnect"),
        _ => s.default.clone(),
    };
    assert!(!is_wanted(&settings, "server", &when_chat));
    assert!(is_wanted(&settings, "titleOnly", &when_chat));
}

fn toml_settings_from_cargo() -> Value {
    let w = World::new();
    let fake = w.fake().start();
    drop(fake);
    let mut rows = Vec::new();
    let section = CARGO.split("settings = [").nth(1).unwrap();
    for line in section.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("{ key = ") {
            let key = trimmed.split("key = \"").nth(1).unwrap().split('"').next().unwrap();
            let kind = trimmed.split("kind = \"").nth(1).unwrap().split('"').next().unwrap();
            let default = if trimmed.contains("default = false") {
                json!(false)
            } else if trimmed.contains("default = true") {
                json!(true)
            } else if trimmed.contains("default = \"bark\"") {
                json!("bark")
            } else if trimmed.contains("default = \"\"") {
                json!("")
            } else if trimmed.contains("default = 5") {
                json!(5)
            } else {
                json!([])
            };
            let mut item = json!({
                "key": key,
                "kind": kind,
                "title": { "zh": key, "en": key },
                "default": default,
            });
            if let Some(after_show) = trimmed.split("show_if = { ").nth(1) {
                let inner = after_show.split(" }").next().unwrap();
                let dep = inner.split("key = \"").nth(1).unwrap().split('"').next().unwrap();
                let is_part = inner.split("is = ").nth(1).unwrap();
                let is_val = if is_part == "true" {
                    json!(true)
                } else {
                    json!(is_part.trim_matches('"'))
                };
                item["show_if"] = json!({ "key": dep, "is": is_val });
            }
            rows.push(item);
        }
    }
    Value::Array(rows)
}

#[test]
fn every_surface_and_state_passes_shared_audit_in_zh_and_en() {
    assert_texts(Push::TEXT);

    for locale in LOCALES {
        let w = World::new();
        let mut off = w.fake().locale(locale).start();
        off.audit(&settings_surface());
        off.audit(&onboarding_surface());

        let w = World::new();
        let mut bark_empty = w.fake().locale(locale).setting("enabled", true).start();
        bark_empty.audit(&settings_surface());
        bark_empty.audit(&onboarding_surface());

        bark_empty.fill(&settings_surface(), "key", json!("bad key"));
        bark_empty.audit(&settings_surface());
        bark_empty.audit(&onboarding_surface());

        bark_empty.fill(&settings_surface(), "key", json!("https://api.day.app/validKey_1/test"));
        bark_empty.audit(&settings_surface());
        bark_empty.audit(&onboarding_surface());

        w.net.answer(ok_reply());
        bark_empty.command("test");
        bark_empty.audit(&settings_surface());
        bark_empty.audit(&banner_surface());

        bark_empty.emit(AgentsV1::sessions(), &Vec::<Session>::new());
        bark_empty.emit(AgentsV1::sessions(), &vec![session("q1", Status::Waiting, true)]);
        bark_empty.change_settings(BTreeMap::from([("mutedHosts".into(), json!(["lab-box"]))]));
        bark_empty.audit(&settings_surface());

        let w = World::new();
        w.secrets.put("test-plugin", SECRET_NAME, "macKey123");
        let mut mac = w
            .fake()
            .locale(locale)
            .system("macos")
            .setting("enabled", true)
            .setting("server", "ftp://bad")
            .start();
        mac.audit(&settings_surface());
        mac.audit(&onboarding_surface());

        let w = World::new();
        w.legacy.put(LEGACY_KEY, OLD_SAMPLE);
        let mut chat = w
            .fake()
            .locale(locale)
            .setting("enabled", true)
            .setting("channel", "ccConnect")
            .setting("titleOnly", true)
            .start();
        chat.audit(&settings_surface());
        chat.command("test");
        chat.audit(&settings_surface());
        chat.audit(&banner_surface());
    }

    let narrow = Frame { width: 280, height: 320, dark: true };
    let wide = Frame { width: 640, height: 420, dark: false };
    for locale in LOCALES {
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
fn key_save_clear_validation_command_banner_and_stale_status_cleanup_work() {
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

    fake.change_settings(BTreeMap::from([("channel".into(), json!("ccConnect"))]));
    fake.command("test");
    assert_eq!(fake.plugin().status, Some(StatusNote::ChatUnavailable));
    fake.change_settings(BTreeMap::from([("channel".into(), json!("bark"))]));
    assert_eq!(fake.plugin().status, None);

    fake.change_settings(BTreeMap::from([("server".into(), json!("ftp://bad"))]));
    fake.command("test");
    assert_eq!(fake.plugin().status, Some(StatusNote::Error(BarkError::Scheme)));
    fake.change_settings(BTreeMap::from([("server".into(), json!(""))]));
    assert_eq!(fake.plugin().status, None);

    fake.fill(&page, "clear", Value::Null);
    assert_eq!(fake.plugin().status, Some(StatusNote::KeyCleared));
    assert!(!fake.plugin().has_bark_key);

    fake.command("test");
    assert_eq!(fake.plugin().status, Some(StatusNote::Error(BarkError::NoKey)));
    assert_eq!(fake.banner(TEST_BANNER).unwrap().title, "还没有填 Bark 设备 Key。");
}

#[test]
fn queue_waits_for_lock_drops_seen_unlisted_or_moved_and_sends_newest_three_in_descending_snapshots() {
    let w = World::new();
    w.secrets.put("test-plugin", SECRET_NAME, "k123");
    let mut fake = w.fake().setting("enabled", true).setting("awayMinutes", 5).start();

    let baseline = vec![session("old", Status::Waiting, true)];
    fake.emit(AgentsV1::sessions(), &baseline);
    assert_eq!(fake.plugin().queued_count(), 0);
    assert!(w.net.asked().is_empty());

    let mut working = session("s1", Status::Working, true);
    let mut hidden = session("hidden", Status::Waiting, true);
    hidden.listed = false;
    fake.emit(AgentsV1::sessions(), &vec![hidden.clone(), working.clone(), baseline[0].clone()]);
    assert_eq!(fake.plugin().queued_count(), 0);

    working.status = Status::Waiting;
    working.updated_ms = FIXED_NOW_MS + 10;
    let mut s2 = session("s2", Status::Done, true);
    s2.updated_ms = FIXED_NOW_MS + 20;
    let mut archived = session("arch", Status::Done, true);
    archived.updated_ms = FIXED_NOW_MS + 25;
    let mut s3 = session("s3", Status::Failed, true);
    s3.title = "token=secret_abc fix".into();
    s3.updated_ms = FIXED_NOW_MS + 30;
    let mut s4 = session("s4", Status::Done, true);
    s4.updated_ms = FIXED_NOW_MS + 40;
    let mut s5 = session("s5", Status::Waiting, true);
    s5.updated_ms = FIXED_NOW_MS + 50;
    let mut s0 = session("s0", Status::Done, true);
    s0.updated_ms = FIXED_NOW_MS + 5;

    fake.emit(
        AgentsV1::sessions(),
        &vec![
            s5.clone(),
            s4.clone(),
            s3.clone(),
            archived.clone(),
            s2.clone(),
            working.clone(),
            s0.clone(),
            hidden,
            baseline[0].clone(),
        ],
    );
    assert_eq!(fake.plugin().queued_count(), 7);
    assert!(w.net.asked().is_empty());
    assert!(w.timer.set_ids().contains(&"flush".to_owned()));

    working.status = Status::Working;
    s2.unseen = false;
    archived.listed = false;
    fake.emit(
        AgentsV1::sessions(),
        &vec![s5, s4, s3, archived, s2, working, s0, baseline[0].clone()],
    );
    assert_eq!(fake.plugin().queued_count(), 4);

    for _ in 0..3 {
        w.net.answer(ok_reply());
    }
    w.power.set_locked(true);
    fake.emit(PowerV1::lock(), &());

    let asked = w.net.asked();
    assert_eq!(asked.len(), 3);
    assert_eq!(fake.plugin().queued_count(), 0);
    assert!(!w.timer.set_ids().contains(&"flush".to_owned()));
    assert_eq!(pushed_titles(&w.net), ["token=[REDACTED] fix", "task s4", "task s5"]);

    let Part::Text { text } = &asked[0].body[0] else { panic!("expected text") };
    let payload: Value = serde_json::from_str(text).unwrap();
    assert_eq!(payload["body"], "Claude Code 出错了");
    assert!(!text.contains("secret_abc"));

    fake.emit(PowerV1::lock(), &());
    assert_eq!(w.net.asked().len(), 3);
}

#[test]
fn startup_empty_snapshot_ignores_older_sessions_and_fast_failed_to_done_turn_pushes() {
    let w = World::new();
    w.secrets.put("test-plugin", SECRET_NAME, "k123");
    let mut fake = w.fake().setting("enabled", true).setting("awayMinutes", 0).start();

    fake.emit(AgentsV1::sessions(), &Vec::<Session>::new());
    let mut pre_existing_wait = session("pre-w", Status::Waiting, true);
    pre_existing_wait.updated_ms = FIXED_NOW_MS - 5_000;
    let mut pre_existing_fail = session("pre-f", Status::Failed, true);
    pre_existing_fail.updated_ms = FIXED_NOW_MS - 2_000;
    fake.emit(AgentsV1::sessions(), &vec![pre_existing_fail.clone(), pre_existing_wait]);
    assert!(w.net.asked().is_empty(), "sessions from before startup must not push after empty []");

    fake.pass(60_000);
    let mut stale_unhidden = session("stale-done", Status::Done, true);
    stale_unhidden.updated_ms = FIXED_NOW_MS + 10_000;
    fake.emit(AgentsV1::sessions(), &vec![stale_unhidden, pre_existing_fail.clone()]);
    assert!(w.net.asked().is_empty(), "50s-old first-seen Done session must not push");

    w.net.answer(ok_reply());
    let mut retried_done = pre_existing_fail;
    retried_done.status = Status::Done;
    retried_done.turn_ms = 2;
    retried_done.updated_ms = FIXED_NOW_MS + 60_000;
    fake.emit(AgentsV1::sessions(), &vec![retried_done]);
    assert_eq!(pushed_titles(&w.net), ["task pre-f"]);
}

#[test]
fn lock_event_during_inflight_is_locked_triggers_immediate_recheck() {
    let net = Arc::new(FakeNet::default());
    let secrets = Arc::new(FakeSecrets::default());
    secrets.put("test-plugin", SECRET_NAME, "k123");
    let mut fake = Fake::<Push>::new()
        .manifest(CARGO)
        .at(FIXED_NOW_MS)
        .setting("enabled", true)
        .setting("awayMinutes", 5)
        .serve::<NetV1>(net.clone())
        .serve::<SecretsV1>(secrets)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();

    fake.emit(AgentsV1::sessions(), &Vec::<Session>::new());
    fake.emit(AgentsV1::sessions(), &vec![session("race1", Status::Waiting, true)]);
    let first_call = fake
        .calls()
        .iter()
        .find(|c| c.service == "power/v1" && c.method == "is_locked")
        .expect("first is_locked call")
        .id;

    fake.emit(PowerV1::lock(), &());
    fake.reply(first_call, &Locked { locked: false });

    let second_call = fake
        .calls()
        .iter()
        .find(|c| c.service == "power/v1" && c.method == "is_locked")
        .expect("recheck is_locked call after lock event during in-flight query")
        .id;
    net.answer(ok_reply());
    fake.reply(second_call, &Locked { locked: true });
    assert_eq!(pushed_titles(&net), ["task race1"]);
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
fn five_thousand_sessions_and_multi_mb_legacy_payload_stay_bounded_and_request_afresh() {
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
    assert!(fake.wants_afresh(), "large paced legacy import should request start_afresh");
    assert_eq!(fake.plugin().cc_connect.len(), 20);
    assert!(fake.plugin().cc_connect.values().all(|h| h.chats.len() == 20));
    assert!(!w.timer.waits().is_empty(), "large legacy JSON should pace via timer.wait");

    fake.emit(AgentsV1::sessions(), &Vec::<Session>::new());
    let many: Vec<Session> = (0..5_000)
        .rev()
        .map(|i| {
            let mut s = session(&format!("s{i}"), Status::Done, true);
            s.updated_ms = FIXED_NOW_MS + i as u64;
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
    assert_eq!(pushed_titles(&w.net), ["task s4997", "task s4998", "task s4999"]);
    assert_eq!(fake.plugin().queued_count(), 0);

    let w_bloated = World::new();
    let bloated_3_5_mb = format!("{{\"enabled\":true,\"pad\":\"{}\"}}", "x".repeat(3_500_000));
    w_bloated.legacy.put(LEGACY_KEY, &bloated_3_5_mb);
    let bloated_fake = w_bloated.fake().start();
    assert!(bloated_fake.plugin().imported);
    assert!(bloated_fake.wants_afresh());
    assert!(bloated_fake.plugin().cc_connect.is_empty());
}

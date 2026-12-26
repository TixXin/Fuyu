use std::sync::Arc;

use agent_notices::old::{OLD_SEEN_KEY, OLD_SETTINGS_KEY, OLD_SOUNDS_KEY, map_old_settings, parse_old_seen};
use agent_notices::{AgentNotices, SOUNDS_PAGE};
use fuyu_contracts_agents::{
    Session,
    agents::{Agents, AgentsV1, Key},
    jump::{FakeTerminals, Landed, TerminalsV1},
};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::api::{BoxFuture, Caller, Point};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Failure, Surface};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_desktop::windows::{FakeWindows, WindowsV1};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_sound::audio::{AudioV1, FakeAudio};
use serde_json::json;

const CARGO: &str = include_str!("../Cargo.toml");

#[derive(Default)]
struct EmptyAgents;

impl Agents for EmptyAgents {
    fn sessions(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Vec<Session>, Failure>> {
        Box::pin(std::future::ready(Ok(Vec::new())))
    }

    fn open(&self, _: Caller, _: Key) -> BoxFuture<'_, Result<Landed, Failure>> {
        Box::pin(std::future::ready(Ok(Landed::default())))
    }
}

#[test]
fn legacy_settings_apply_old_user_fallbacks_and_split_waiting_switch() {
    let (carried, pack) = map_old_settings(Some(r#"{"agentAlertWaiting":false}"#), None);
    assert_eq!(carried.get("agentAlertApproval"), Some(&json!(false)));
    assert_eq!(carried.get("agentAlertQuestion"), Some(&json!(false)));
    assert_eq!(carried.get("agentAlertStarted"), Some(&json!("everyTurn")));
    assert_eq!(carried.get("agentAlertSeconds"), Some(&json!(5)));
    assert_eq!(carried.get("agentRemindSeconds"), Some(&json!(60)));
    assert_eq!(carried.get("soundQuietWhenInFront"), Some(&json!(true)));
    let events = carried["soundEvents"].as_array().expect("events");
    assert!(!events.contains(&json!("start")));
    assert!(!events.contains(&json!("ack")));
    assert!(!events.contains(&json!("idle")));
    assert!(events.contains(&json!("complete")));
    assert_eq!(pack, None);

    let (split, pack2) = map_old_settings(
        Some(r#"{"agentAlertWaiting":false,"agentAlertQuestion":true,"agentNoticeStyle":"compact"}"#),
        Some(r#"{"enabled":true,"volume":45,"pack":"kalimba-1","events":{"start":true},"quietHours":{"enabled":true,"start":"23:00","end":"07:00"}}"#),
    );
    assert_eq!(split.get("agentAlertApproval"), Some(&json!(false)));
    assert_eq!(split.get("agentAlertQuestion"), Some(&json!(true)));
    assert_eq!(split.get("agentNoticeStyle"), Some(&json!("compact")));
    assert_eq!(split.get("soundVolume"), Some(&json!(45)));
    assert_eq!(split.get("soundQuietHours"), Some(&json!(true)));
    assert_eq!(split.get("soundQuietStart"), Some(&json!("23:00")));
    assert_eq!(pack2.as_deref(), Some("kalimba-1"));

    let seen = parse_old_seen(
        Some(r#"{"seen":[["claudeCode:s1",1200],["codex:s2",3400]]}"#),
        Some(r#"{"claudeCode:s0":900}"#),
    );
    assert_eq!(seen.len(), 3);
}

#[test]
fn migration_retries_when_incomplete_and_reads_old_packs_and_seen_turns_without_modifying_old_home() {
    let legacy = Arc::new(FakeLegacy::default());
    let fs = Arc::new(FakeFs::default());
    legacy.set_home("/old/.fuyu");
    legacy.set_incomplete(true);
    legacy.put(OLD_SETTINGS_KEY, r#"{"agentNoticeClick":"page"}"#);
    legacy.put(OLD_SOUNDS_KEY, r#"{"pack":"retro-pack","volume":60}"#);
    legacy.put(OLD_SEEN_KEY, r#"{"claudeCode:seen-old":500}"#);
    legacy.choose("agentNoticeStyle");

    fs.put(
        "/old/.fuyu/agent-attention.json",
        br#"{"seen":[["codex:att-1",777]]}"#.to_vec(),
    );
    fs.put(
        "/old/.fuyu/sound-packs/retro-pack/pack.json",
        br#"{"id":"retro-pack","name":"Retro Chimes","author":"Me","license":"CC0","sounds":{"complete":"complete.wav"}}"#.to_vec(),
    );
    fs.put("/old/.fuyu/sound-packs/retro-pack/complete.wav", vec![1_u8; 128]);

    let make_fake = |state: Option<serde_json::Value>| {
        let mut builder = Fake::<AgentNotices>::new()
            .manifest(CARGO)
            .serve::<AgentsV1>(Arc::new(EmptyAgents))
            .serve::<TerminalsV1>(Arc::new(FakeTerminals::default()))
            .serve::<IslandV1>(Arc::new(FakeIsland::default()))
            .serve::<AudioV1>(Arc::new(FakeAudio::default()))
            .serve::<FsV1>(fs.clone())
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .serve::<WindowsV1>(Arc::new(FakeWindows::default()))
            .serve::<ShellIntegrationV1>(Arc::new(FakeShellIntegration::default()))
            .serve::<LegacyV1>(legacy.clone());
        if let Some(saved) = state {
            builder = builder.state(saved);
        }
        builder.start()
    };

    let mut fake = make_fake(None);
    assert!(!fake.plugin().migrated);
    assert_eq!(fake.plugin().pack, "retro-pack");
    assert_eq!(legacy.carried().get("agentNoticeClick"), Some(&json!("page")));
    assert!(!legacy.carried().contains_key("agentNoticeStyle"));
    assert_eq!(fake.plugin().packs.len(), 1);
    assert_eq!(fake.plugin().packs[0].name, "Retro Chimes");

    let saved = fake.stop();
    legacy.set_incomplete(false);
    let mut fake2 = make_fake(Some(saved));
    assert!(fake2.plugin().migrated);

    let sounds_page = Surface::new(Point::Settings, SOUNDS_PAGE);
    fake2.show(&sounds_page);
    fake2.fill(&sounds_page, "ask-remove:retro-pack", serde_json::Value::Null);
    fake2.click(&sounds_page, "确认删除");
    assert!(fake2.plugin().packs.is_empty());
    assert!(fs.file("/old/.fuyu/sound-packs/retro-pack/pack.json").is_some());
}

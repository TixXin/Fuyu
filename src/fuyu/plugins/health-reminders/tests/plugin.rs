use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::api::{Frame, Inbound, Outbound, Point, Start, UserAct};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{Action, Clock, Level, check};
use fuyu_plugin::{Node, Plugin, Runtime, Surface};
use fuyu_system_base::timer::{Acted, Due, FakeTimer, Now, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::power::{FakePower, PowerV1};
use fuyu_system_sound::audio::{AudioV1, FakeAudio};
use health_reminders::model::{
    BREAK_SNOOZE_MS, BreakIcon, MIN_MS, TIMER_EYE, TIMER_EYE_REST, TIMER_MIDNIGHT, TIMER_SEDENTARY,
    TIMER_WATER,
};
use health_reminders::page::{BREAK_MINUTES_INPUT, BREAK_NAME_INPUT};
use health_reminders::{
    Act, HealthReminders, PAGE_MAIN, SETTINGS_BREAKS, TRAIL_BAR, WIDGET_SUMMARY,
};
use serde_json::json;

const CARGO: &str = include_str!("../Cargo.toml");
const NOW: u64 = 1_800_000_000_000;

struct World {
    timer: Arc<FakeTimer>,
    power: Arc<FakePower>,
    audio: Arc<FakeAudio>,
    fs: Arc<FakeFs>,
    island: Arc<FakeIsland>,
    legacy: Arc<FakeLegacy>,
}

impl World {
    fn new() -> Self {
        Self {
            timer: Arc::new(FakeTimer::default()),
            power: Arc::new(FakePower::default()),
            audio: Arc::new(FakeAudio::default()),
            fs: Arc::new(FakeFs::default()),
            island: Arc::new(FakeIsland::default()),
            legacy: Arc::new(FakeLegacy::default()),
        }
    }

    fn fake(&self) -> Fake<HealthReminders> {
        Fake::<HealthReminders>::new()
            .manifest(CARGO)
            .at(NOW)
            .serve::<TimerV1>(self.timer.clone())
            .serve::<PowerV1>(self.power.clone())
            .serve::<AudioV1>(self.audio.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<LegacyV1>(self.legacy.clone())
    }
}

fn page() -> Surface {
    Surface::page(PAGE_MAIN)
}

fn widget() -> Surface {
    Surface::new(Point::Widget, WIDGET_SUMMARY)
}

fn settings_page() -> Surface {
    Surface::new(Point::Settings, SETTINGS_BREAKS)
}

fn due(id: &str, at: u64) -> Due {
    Due { id: id.into(), seq: 1, due_ms: at as i64, fired_ms: at as i64, missed: false }
}

#[test]
fn texts_are_aligned_and_sedentary_water_eye_flows_work() {
    assert_texts(HealthReminders::TEXT);
    let world = World::new();
    let mut fake = world.fake().start();

    let ids = world.timer.set_ids();
    assert!(ids.contains(&TIMER_MIDNIGHT.to_owned()));
    assert!(ids.contains(&TIMER_SEDENTARY.to_owned()));
    assert!(ids.contains(&TIMER_WATER.to_owned()));
    assert!(ids.contains(&TIMER_EYE.to_owned()));

    fake.pass(45 * MIN_MS);
    fake.emit(TimerV1::due(), &due(TIMER_SEDENTARY, fake.now()));
    assert!(fake.plugin().sedentary.is_due());
    assert!(fake.texts(&page()).iter().any(|t| t.contains("该起身活动了")));

    fake.click(&page(), "已起身");
    assert_eq!(fake.plugin().stands_today, 1);
    assert!(!fake.plugin().sedentary.is_due());

    fake.click(&page(), "+1 杯");
    assert_eq!(fake.plugin().cups_today, 1);
    fake.click(&page(), "减一杯");
    assert_eq!(fake.plugin().cups_today, 0);
    for _ in 0..8 {
        fake.click(&page(), "+1 杯");
    }
    assert_eq!(fake.plugin().cups_today, 8);
    assert!(fake.texts(&page()).iter().any(|t| t.contains("已达标")));
    assert!(!world.timer.set_ids().contains(&TIMER_WATER.to_owned()));

    fake.click(&page(), "减一杯");
    assert_eq!(fake.plugin().cups_today, 7);
    assert!(world.timer.set_ids().contains(&TIMER_WATER.to_owned()));

    fake.emit(TimerV1::due(), &due(TIMER_EYE, fake.now()));
    assert!(fake.plugin().eye.is_due());
    fake.click(&page(), "开始休息");
    assert!(fake.plugin().eye_resting_until.is_some());
    assert!(world.timer.set_ids().contains(&TIMER_EYE_REST.to_owned()));
    fake.pass(20_000);
    fake.emit(TimerV1::due(), &due(TIMER_EYE_REST, fake.now()));
    assert_eq!(fake.plugin().eye_rests_today, 1);
    assert!(fake.plugin().eye_resting_until.is_none());
    assert!(world.timer.set_ids().contains(&TIMER_EYE.to_owned()));
}

#[test]
fn notice_snooze_and_done_target_the_exact_reminder_in_zh_and_en() {
    for locale in ["zh-CN", "en"] {
        let world = World::new();
        let mut fake = world
            .fake()
            .locale(locale)
            .setting("sedentarySnoozeMinutes", 12)
            .setting("waterSnoozeMinutes", 15)
            .setting("eyeSnoozeMinutes", 7)
            .start();

        fake.emit(TimerV1::due(), &due(TIMER_SEDENTARY, fake.now()));
        fake.emit(TimerV1::acted(), &Acted { id: TIMER_SEDENTARY.into(), action: "snooze".into() });
        assert!(fake.plugin().sedentary.is_snoozed());
        assert!(!fake.plugin().water.is_snoozed());
        assert!(!fake.plugin().eye.is_snoozed());
        assert_eq!(world.timer.set_for(TIMER_SEDENTARY), Some(12 * MIN_MS));

        fake.emit(TimerV1::due(), &due(TIMER_WATER, fake.now()));
        fake.emit(TimerV1::acted(), &Acted { id: TIMER_WATER.into(), action: "snooze".into() });
        assert!(fake.plugin().water.is_snoozed());
        assert_eq!(world.timer.set_for(TIMER_WATER), Some(15 * MIN_MS));

        fake.emit(TimerV1::due(), &due(TIMER_EYE, fake.now()));
        fake.emit(TimerV1::acted(), &Acted { id: TIMER_EYE.into(), action: "snooze".into() });
        assert!(fake.plugin().eye.is_snoozed());
        assert_eq!(world.timer.set_for(TIMER_EYE), Some(7 * MIN_MS));

        fake.emit(TimerV1::acted(), &Acted { id: TIMER_WATER.into(), action: "done".into() });
        assert_eq!(fake.plugin().cups_today, 1);
        fake.emit(TimerV1::acted(), &Acted { id: TIMER_SEDENTARY.into(), action: "done".into() });
        assert_eq!(fake.plugin().stands_today, 1);
        fake.emit(TimerV1::acted(), &Acted { id: TIMER_EYE.into(), action: "done".into() });
        assert_eq!(fake.plugin().eye_rests_today, 1);
    }
}

#[test]
fn manual_pause_lock_and_sleep_respect_away_behavior_and_never_count_sleep() {
    let world = World::new();
    let mut fake = world.fake().start();
    fake.pass(15 * MIN_MS);
    fake.command("togglePause");
    assert!(fake.plugin().manual_paused);
    assert_eq!(fake.plugin().sedentary.elapsed_ms, 15 * MIN_MS);
    assert!(!world.timer.set_ids().contains(&TIMER_SEDENTARY.to_owned()));

    fake.pass(30 * MIN_MS);
    fake.command("togglePause");
    assert!(!fake.plugin().manual_paused);
    assert_eq!(world.timer.set_for(TIMER_SEDENTARY), Some(30 * MIN_MS));

    fake.pass(5 * MIN_MS);
    fake.emit(PowerV1::lock(), &());
    assert!(fake.plugin().locked);
    assert_eq!(fake.plugin().sedentary.elapsed_ms, 0);
    assert_eq!(fake.plugin().eye.elapsed_ms, 0);
    assert_eq!(fake.plugin().water.elapsed_ms, 20 * MIN_MS);
    fake.emit(PowerV1::unlock(), &());
    assert!(!fake.plugin().locked);
    assert_eq!(world.timer.set_for(TIMER_SEDENTARY), Some(45 * MIN_MS));

    fake.pass(10 * MIN_MS);
    fake.emit(PowerV1::sleep(), &());
    fake.pass(180 * MIN_MS);
    fake.emit(PowerV1::wake(), &());
    assert!(!fake.plugin().sedentary.is_due());
    assert_eq!(fake.plugin().sedentary.elapsed_ms, 0);
    assert_eq!(fake.plugin().eye.elapsed_ms, 0);
    assert_eq!(fake.plugin().water.elapsed_ms, 30 * MIN_MS);

    let pause_world = World::new();
    let mut pause_fake = pause_world.fake().setting("awayBehavior", "pause").start();
    pause_fake.pass(12 * MIN_MS);
    pause_fake.emit(PowerV1::lock(), &());
    assert_eq!(pause_fake.plugin().sedentary.elapsed_ms, 12 * MIN_MS);
    pause_fake.pass(60 * MIN_MS);
    pause_fake.emit(PowerV1::unlock(), &());
    assert_eq!(pause_fake.plugin().sedentary.elapsed_ms, 12 * MIN_MS);
    assert_eq!(pause_world.timer.set_for(TIMER_SEDENTARY), Some(33 * MIN_MS));

    pause_fake.emit(PowerV1::sleep(), &());
    pause_fake.pass(180 * MIN_MS);
    pause_fake.emit(PowerV1::wake(), &());
    assert!(!pause_fake.plugin().sedentary.is_due());
    assert_eq!(pause_fake.plugin().sedentary.elapsed_ms, 12 * MIN_MS);
}

#[test]
fn pc_off_or_missed_due_does_not_count_as_sitting_while_quick_restart_keeps_elapsed() {
    let world = World::new();
    let mut first = world.fake().start();
    first.pass(40 * MIN_MS);
    first.command("drink");
    let state = first.stop();

    let quick_world = World::new();
    let quick = quick_world.fake().state(state.clone()).at(NOW + 41 * MIN_MS).start();
    assert_eq!(quick.plugin().sedentary.remaining(quick.now(), 45 * MIN_MS), 4 * MIN_MS);
    assert_eq!(quick.plugin().cups_today, 1);

    let off_world = World::new();
    let mut off = off_world.fake().state(state).at(NOW + 180 * MIN_MS).start();
    assert!(!off.plugin().sedentary.is_due());
    assert_eq!(off.plugin().sedentary.elapsed_ms, 0);
    assert_eq!(off.plugin().cups_today, 1);

    off.emit(
        TimerV1::due(),
        &Due {
            id: TIMER_SEDENTARY.into(),
            seq: 2,
            due_ms: off.now() as i64 - (10 * MIN_MS) as i64,
            fired_ms: off.now() as i64,
            missed: true,
        },
    );
    assert!(!off.plugin().sedentary.is_due());
    assert!(off_world.audio.playing().is_empty());
}

#[test]
fn disabling_reminders_clears_progress_and_cancels_timers() {
    let world = World::new();
    let mut fake = world.fake().start();
    fake.pass(20 * MIN_MS);
    fake.emit(TimerV1::due(), &due(TIMER_EYE, fake.now()));
    assert!(fake.plugin().eye.is_due());

    fake.change_settings(BTreeMap::from([
        ("eyeEnabled".into(), json!(false)),
        ("sedentaryEnabled".into(), json!(false)),
    ]));
    assert!(!fake.plugin().eye.is_due());
    assert_eq!(fake.plugin().eye.elapsed_ms, 0);
    assert_eq!(fake.plugin().sedentary.elapsed_ms, 0);
    assert!(!world.timer.set_ids().contains(&TIMER_EYE.to_owned()));
    assert!(!world.timer.set_ids().contains(&TIMER_SEDENTARY.to_owned()));

    fake.change_settings(BTreeMap::from([("waterEnabled".into(), json!(false))]));
    assert!(fake.texts(&page()).iter().any(|t| t.contains("均已关闭")));
    fake.click(&page(), "打开设置");
    assert_eq!(world.island.settings_asked(), [""]);
}

#[test]
fn midnight_rollover_clock_shift_and_sound_chime_work() {
    let world = World::new();
    let mut fake = world.fake().setting("sound", true).start();
    fake.command("drink");
    fake.command("stand");
    fake.command("eyeRestDone");
    assert_eq!((fake.plugin().cups_today, fake.plugin().stands_today, fake.plugin().eye_rests_today), (1, 1, 1));

    fake.emit(TimerV1::due(), &due(TIMER_SEDENTARY, fake.now()));
    assert_eq!(world.audio.playing(), ["health-chime"]);
    assert!(world.fs.file("data/test-plugin/chime.wav").is_some());

    fake.pass(24 * 3_600_000);
    fake.emit(TimerV1::due(), &due(TIMER_MIDNIGHT, fake.now()));
    assert_eq!((fake.plugin().cups_today, fake.plugin().stands_today, fake.plugin().eye_rests_today), (0, 0, 0));

    fake.emit(TimerV1::clock(), &Now { unix_ms: fake.now() as i64, utc_offset_minutes: -300 });
    assert_eq!(fake.plugin().utc_offset_minutes, -300);
}

#[test]
fn custom_break_reminders_support_add_validate_snooze_toggle_and_confirm_delete() {
    let world = World::new();
    let mut fake = world.fake().start();
    fake.click(&page(), "添加提醒");
    fake.type_into(&page(), BREAK_NAME_INPUT, "伸展肩颈");
    fake.submit(&page(), BREAK_MINUTES_INPUT, "0");
    assert!(fake.texts(&page()).iter().any(|t| t.contains("1 到 480")));
    assert!(fake.plugin().custom_breaks.is_empty());

    fake.act(
        &page(),
        UserAct { action: Action::of(&Act::DraftIcon), value: Some(json!(["stretch"])), ..UserAct::default() },
    );
    fake.submit(&page(), BREAK_MINUTES_INPUT, "25");
    assert_eq!(fake.plugin().custom_breaks.len(), 1);
    let item = &fake.plugin().custom_breaks[0];
    assert_eq!(item.name, "伸展肩颈");
    assert_eq!(item.minutes, 25);
    assert_eq!(item.icon, BreakIcon::Stretch);
    let tid = item.timer_id();
    assert!(world.timer.set_ids().contains(&tid));

    fake.emit(TimerV1::due(), &due(&tid, fake.now()));
    assert!(fake.plugin().custom_breaks[0].slot.is_due());
    fake.emit(TimerV1::acted(), &Acted { id: tid.clone(), action: "snooze".into() });
    assert!(fake.plugin().custom_breaks[0].slot.is_snoozed());
    assert_eq!(world.timer.set_for(&tid), Some(BREAK_SNOOZE_MS));

    fake.emit(TimerV1::acted(), &Acted { id: tid.clone(), action: "done".into() });
    assert!(!fake.plugin().custom_breaks[0].slot.is_due());
    assert!(!fake.plugin().custom_breaks[0].slot.is_snoozed());

    fake.toggle(&page(), "启用 伸展肩颈", false);
    assert!(!fake.plugin().custom_breaks[0].enabled);
    assert!(!world.timer.set_ids().contains(&tid));

    fake.click(&settings_page(), "删除");
    assert_eq!(fake.asking(&settings_page()), ["确定删除？"]);
    assert_eq!(fake.plugin().custom_breaks.len(), 1);
    fake.click(&settings_page(), "确定删除？");
    assert!(fake.plugin().custom_breaks.is_empty());
}

#[test]
fn collapsed_bar_widget_narrow_layout_and_error_states_render_cleanly() {
    let world = World::new();
    let mut fake = world.fake().setting("showInBar", true).setting("barMetric", "next").start();
    let bar = fake.trail(TRAIL_BAR).expect("bar shown");
    assert_eq!(bar.level, Level::Ambient);
    assert!(matches!(bar.time, Some(Clock::Countdown(_))));

    fake.change_settings(BTreeMap::from([("barMetric".into(), json!("water"))]));
    assert_eq!(fake.trail(TRAIL_BAR).unwrap().text, "0/8");

    fake.emit(TimerV1::due(), &due(TIMER_SEDENTARY, fake.now()));
    let urgent = fake.trail(TRAIL_BAR).unwrap();
    assert_eq!(urgent.level, Level::Urgent);
    assert_eq!(urgent.text, "起身");

    fake.change_settings(BTreeMap::from([("showInBar".into(), json!(false))]));
    assert_eq!(fake.trail(TRAIL_BAR), None);

    assert!(fake.texts(&widget()).iter().any(|t| t == "已起身"));
    let mut rt = Runtime::<HealthReminders>::default();
    rt.set_clock(NOW);
    let _ = rt.turn(vec![Ok(Inbound::Start(Box::new(Start {
        id: 1,
        protocol: fuyu_plugin::api::PROTOCOL,
        settings: BTreeMap::new(),
        state: None,
        memory: None,
        locale: "zh-CN".into(),
        utc_offset_min: 480,
        data_dir: String::new(),
        system: "windows".into(),
    })))]);
    let out = rt.turn(vec![Ok(Inbound::Render {
        id: 2,
        surface: widget(),
        frame: Frame { width: 96, height: 98, dark: true },
    })]);
    let compact_node = out
        .into_iter()
        .find_map(|msg| match msg {
            Outbound::Done { id: 2, body } => serde_json::from_str::<Node>(body.get()).ok(),
            _ => None,
        })
        .expect("compact widget rendered");
    assert_eq!(check(&compact_node), Ok(()));
    let compact_json = serde_json::to_string(&compact_node).unwrap();
    assert!(compact_json.contains("+1 杯"));

    let mut no_island = Fake::<HealthReminders>::new()
        .manifest(CARGO)
        .locale("en")
        .at(NOW)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<PowerV1>(Arc::new(FakePower::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .serve::<FsV1>(Arc::new(FakeFs::default()))
        .start();
    no_island.click(&page(), "Settings");
    let call_id = no_island
        .calls()
        .iter()
        .find(|c| c.method == "settings")
        .expect("settings call")
        .id;
    no_island.fail(call_id, "unsupported", "not allowed");
    assert!(no_island.texts(&page()).iter().any(|t| t.contains("not allowed")));
    no_island.click(&page(), "Dismiss");
    assert!(no_island.plugin().problem.is_empty());
}

#[test]
fn every_surface_passes_the_shared_checks_from_empty_to_full() {
    for locale in LOCALES {
        let world = World::new();
        let mut fake = world.fake().locale(locale).setting("showInBar", true).start();
        let bar = Surface::new(Point::Collapsed, TRAIL_BAR);
        let surfaces = [page(), widget(), settings_page(), bar];
        let audit = |fake: &mut Fake<HealthReminders>| {
            for surface in &surfaces {
                fake.audit(surface);
            }
        };
        audit(&mut fake);
        fake.act(&page(), UserAct { action: Action::of(&Act::ToggleAddBreak), ..UserAct::default() });
        audit(&mut fake);
        for n in 0..8 {
            if !fake.plugin().draft.open {
                fake.act(&page(), UserAct { action: Action::of(&Act::ToggleAddBreak), ..UserAct::default() });
            }
            fake.type_into(&page(), BREAK_NAME_INPUT, &format!("{n} {}", (if locale.starts_with("zh") { "长" } else { "w" }).repeat(40)));
            fake.type_into(&page(), BREAK_MINUTES_INPUT, "480");
            fake.act(&page(), UserAct { action: Action::of(&Act::SaveBreak), ..UserAct::default() });
        }
        assert_eq!(fake.plugin().custom_breaks.len(), 8);
        audit(&mut fake);
        fake.pass(481 * MIN_MS);
        for id in [TIMER_SEDENTARY, TIMER_WATER, TIMER_EYE] {
            let now = fake.now();
            fake.emit(TimerV1::due(), &due(id, now));
        }
        audit(&mut fake);
        fake.act(&page(), UserAct { action: Action::of(&Act::StartEyeRest), ..UserAct::default() });
        audit(&mut fake);
        fake.act(&page(), UserAct { action: Action::of(&Act::SetPaused(true)), ..UserAct::default() });
        audit(&mut fake);
        fake.change_settings(BTreeMap::from([
            ("sedentaryEnabled".into(), json!(false)),
            ("waterEnabled".into(), json!(false)),
            ("eyeEnabled".into(), json!(false)),
        ]));
        audit(&mut fake);
    }
}

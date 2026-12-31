mod world;

use std::collections::BTreeMap;

use fuyu_plugin::api::UserAct;
use fuyu_plugin::fake::{LOCALES, assert_texts};
use fuyu_plugin::view::{Action, Amount, Playhead, TimedNow};
use fuyu_plugin::Plugin;
use fuyu_system_base::timer::TimerV1;
use serde_json::json;
use teleprompter::model::{FONT_MAX, FONT_MIN, MAX_SCRIPTS, SPEED_MAX, SPEED_MIN};
use teleprompter::{Act, BODY_INPUT, SCRIPTS_LIST, TITLE_INPUT, Teleprompter};

use crate::world::{Builder, FIXED_NOW, OWN_SCRIPTS, bar, due, fresh, page, settings, window};

#[test]
fn texts_match_between_zh_and_en() {
    assert_texts(Teleprompter::TEXT);
}

#[test]
fn fresh_install_loads_samples_and_clears_sample_flag_on_edit() {
    let mut w = fresh();
    assert!(w.fake.plugin().loaded);
    assert!(w.fake.plugin().sample);
    assert_eq!(w.fake.plugin().scripts.len(), 2);
    let texts = w.fake.texts(&page());
    assert!(texts.iter().any(|t| t.contains("当前为示例讲稿")));
    assert!(texts.iter().any(|t| t == "去编辑"));

    w.fake.click(&page(), "去编辑");
    assert!(w.fake.plugin().managing);
    w.fake.click(&page(), "新建讲稿");
    w.fake.type_into(&page(), TITLE_INPUT, "Launch Keynote");
    w.fake.type_into(&page(), BODY_INPUT, "Hello everyone.\nWelcome to the keynote.");
    w.fake.click(&page(), "保存");

    assert!(!w.fake.plugin().sample);
    assert_eq!(w.fake.plugin().scripts.len(), 3);
    assert!(w.fake.plugin().editor.is_none());
    let active = w.fake.plugin().active_script().expect("active");
    assert_eq!(active.title, "Launch Keynote");
    assert!(w.fs.inner.file(OWN_SCRIPTS).is_some());
}

#[test]
fn script_crud_reorder_limits_and_empty_restore() {
    let mut w = fresh();
    let s = settings();

    w.fake.click(&s, "新建讲稿");
    w.fake.click(&s, "保存");
    assert!(w.fake.plugin().editor.is_some());
    assert!(w.fake.texts(&s).iter().any(|t| t.contains("请填写标题或讲稿正文")));

    w.fake.type_into(&s, BODY_INPUT, "Only body without title");
    w.fake.click(&s, "保存");
    assert_eq!(w.fake.plugin().scripts.len(), 3);
    let created_id = w.fake.plugin().active_id.clone().expect("active id");
    assert_eq!(w.fake.plugin().active_script().expect("active").title, "讲稿 3");

    w.fake.pick_row(&s, SCRIPTS_LIST, &[&created_id], "编辑");
    w.fake.type_into(&s, TITLE_INPUT, "Updated Title");
    w.fake.type_into(&s, BODY_INPUT, "Updated body line one\nUpdated body line two");
    w.fake.click(&s, "保存");
    assert_eq!(w.fake.plugin().active_script().expect("active").title, "Updated Title");

    w.fake.pick_row(&s, SCRIPTS_LIST, &[&created_id], "上移");
    assert_eq!(w.fake.plugin().scripts[1].id, created_id);
    w.fake.pick_row(&s, SCRIPTS_LIST, &[&created_id], "下移");
    assert_eq!(w.fake.plugin().scripts[2].id, created_id);

    w.fake.act(
        &s,
        UserAct::new(Action::of(&Act::Reorder))
            .with_list(Some(SCRIPTS_LIST.to_owned()))
            .with_row(Some(created_id.clone()))
            .with_value(Some(json!("sample-intro"))),
    );
    assert_eq!(w.fake.plugin().scripts[0].id, created_id);

    w.fake.pick_row(&s, SCRIPTS_LIST, &[&created_id], "删除");
    assert_eq!(w.fake.plugin().scripts.len(), 2);
    assert_eq!(w.fake.plugin().active_id.as_deref(), Some("sample-intro"));

    let ids: Vec<String> = w.fake.plugin().scripts.iter().map(|it| it.id.clone()).collect();
    for id in ids {
        w.fake.pick_row(&s, SCRIPTS_LIST, &[&id], "删除");
    }
    assert!(w.fake.plugin().scripts.is_empty());
    assert!(w.fake.texts(&page()).iter().any(|t| t == "还没有讲稿"));
    assert!(w.fake.texts(&s).iter().any(|t| t == "恢复示例讲稿"));

    w.fake.click(&s, "恢复示例讲稿");
    assert_eq!(w.fake.plugin().scripts.len(), 2);
    assert!(w.fake.plugin().sample);
}

#[test]
fn fifty_scripts_cap_disables_add_and_blocks_restore_over_real_scripts() {
    let entries: Vec<_> = (0..MAX_SCRIPTS)
        .map(|i| json!({ "id": format!("s-{i}"), "title": format!("Script {i}"), "body": "Body text", "updatedAt": FIXED_NOW }))
        .collect();
    let payload = json!({ "scripts": entries, "activeId": "s-0" }).to_string();
    let fs = std::sync::Arc::new(crate::world::FaultyFs::default());
    fs.inner.put(OWN_SCRIPTS, payload.into_bytes());
    let mut w = Builder::new().fs(fs).start();
    let s = settings();
    assert_eq!(w.fake.plugin().scripts.len(), MAX_SCRIPTS);
    assert!(w.fake.texts(&s).iter().any(|t| t.contains("最多保存 50 份讲稿")));

    w.fake.act(&s, UserAct::new(Action::of(&Act::RestoreSample)));
    assert_eq!(w.fake.plugin().scripts.len(), MAX_SCRIPTS);
    assert!(!w.fake.plugin().sample);
}

#[test]
fn playback_countdown_loop_seek_nudge_and_commands() {
    let mut w = Builder::new().setting("countdownSec", 3).setting("loop", false).start();
    let p = page();

    w.fake.click(&p, "播放");
    assert!(w.fake.plugin().playback.is_counting_down());
    assert!(w.fake.texts(&p).iter().any(|t| t == "即将开始"));
    assert!(w.timer.set_ids().iter().any(|id| id == "countdown"));
    assert!(w.island.held().last().is_some_and(|h| h.held));
    assert_eq!(w.island.stays().last(), Some(&true));

    w.fake.pass(3_000);
    w.fake.emit(TimerV1::due(), &due("countdown", w.fake.now()));
    assert!(!w.fake.plugin().playback.is_counting_down());
    assert!(w.fake.plugin().playback.playing);
    assert!(w.timer.set_ids().iter().any(|id| id == "end"));

    w.fake.pass(2_000);
    w.fake.click(&p, "暂停");
    assert!(!w.fake.plugin().playback.playing);
    assert!(w.fake.plugin().playback.position_ms >= 1_900);
    assert!(w.island.held().last().is_some_and(|h| !h.held));

    w.fake.click(&p, "播放");
    assert!(w.fake.plugin().playback.is_counting_down());
    w.fake.pass(3_000);
    w.fake.emit(TimerV1::due(), &due("countdown", w.fake.now()));

    w.fake.act(
        &p,
        UserAct::new(Action::of(&Act::TimedNow)).with_value(Some(json!(TimedNow::Over))),
    );
    assert!(!w.fake.plugin().playback.playing);
    assert!(w.fake.plugin().playback.ended);
    assert!(w.fake.texts(&p).iter().any(|t| t == "已到末尾"));

    w.fake.command("toggle");
    assert!(w.fake.plugin().playback.playing);
    assert_eq!(w.fake.plugin().playback.position_ms, 0);

    w.fake.command("reset");
    assert!(!w.fake.plugin().playback.playing);
    assert_eq!(w.fake.plugin().playback.position_ms, 0);

    w.fake.click(&p, "下一行");
    assert!(w.fake.plugin().playback.position_ms > 0);
    w.fake.click(&p, "上一行");
    assert_eq!(w.fake.plugin().playback.position_ms, 0);

    w.fake.slide(&p, "讲稿进度", 3000.0);
    assert_eq!(w.fake.plugin().playback.position_ms, 3000);

    w.fake.act(
        &p,
        UserAct::new(Action::of(&Act::SeekLine)).with_value(Some(json!(1500))),
    );
    assert_eq!(w.fake.plugin().playback.position_ms, 1500);

    let mut loop_settings = BTreeMap::new();
    loop_settings.insert("loop".to_owned(), json!(true));
    loop_settings.insert("countdownSec".to_owned(), json!(0));
    w.fake.change_settings(loop_settings);
    w.fake.click(&p, "播放");
    assert!(w.fake.plugin().playback.playing);
    w.fake.emit(TimerV1::due(), &due("end", w.fake.now()));
    assert!(w.fake.plugin().playback.playing);
    assert_eq!(w.fake.plugin().playback.position_ms, 0);
    assert!(!w.fake.plugin().playback.ended);
}

#[test]
fn speed_font_steppers_and_settings_override_behavior() {
    let mut w = fresh();
    let p = page();
    w.fake.click(&p, "加快速度");
    assert_eq!(w.fake.plugin().speed_override, Some(38));
    w.fake.click(&p, "放大字号");
    assert_eq!(w.fake.plugin().font_size_override, Some(17));

    for _ in 0..20 {
        if w.fake.plugin().speed_override == Some(SPEED_MAX) {
            break;
        }
        w.fake.click(&p, "加快速度");
    }
    assert_eq!(w.fake.plugin().speed_override, Some(SPEED_MAX));

    for _ in 0..20 {
        if w.fake.plugin().font_size_override == Some(FONT_MAX) {
            break;
        }
        w.fake.click(&p, "放大字号");
    }
    assert_eq!(w.fake.plugin().font_size_override, Some(FONT_MAX));

    let mut changed = BTreeMap::new();
    changed.insert("speed".to_owned(), json!(SPEED_MIN));
    changed.insert("fontSize".to_owned(), json!(FONT_MIN));
    w.fake.change_settings(changed);
    assert_eq!(w.fake.plugin().speed_override, None);
    assert_eq!(w.fake.plugin().font_size_override, None);
    assert!(w.fake.texts(&p).iter().any(|t| t == "12 px/s"));
    assert!(w.fake.texts(&p).iter().any(|t| t == "13px"));
}

#[test]
fn collapsed_bar_styles_and_independent_window_handoff() {
    let mut w = Builder::new().setting("showInBar", true).setting("barStyle", "percent").start();
    let trail = w.fake.trail("bar").expect("trail");
    assert_eq!(trail.text, "提词");
    assert!(trail.name.contains("产品演示开场白"));
    assert!(trail.icon.is_none());

    w.fake.click(&page(), "播放");
    let playing_trail = w.fake.trail("bar").expect("playing trail");
    assert_eq!(playing_trail.text, "0%");
    assert!(matches!(playing_trail.progress, Some(Amount::Span { .. })));

    let mut cfg = BTreeMap::new();
    cfg.insert("barStyle".to_owned(), json!("icon"));
    w.fake.change_settings(cfg);
    assert!(w.fake.trail("bar").expect("icon trail").icon.is_some());

    let mut cfg2 = BTreeMap::new();
    cfg2.insert("barStyle".to_owned(), json!("title"));
    w.fake.change_settings(cfg2);
    assert!(w.fake.trail("bar").expect("title trail").text.contains("产品演示开场白"));

    w.fake.click(&page(), "在独立窗口打开");
    assert_eq!(w.island.windows_asked().iter().map(|asked| asked.window.as_str()).collect::<Vec<_>>(), ["prompter"]);
    w.fake.show(&window());
    assert!(w.fake.plugin().window_open);
    assert!(w.fake.texts(&page()).iter().any(|t| t == "讲稿在独立窗口里滚动"));
    assert!(w.fake.texts(&window()).iter().any(|t| t == "产品演示开场白"));

    w.fake.click(&page(), "收回到岛上");
    assert!(!w.fake.plugin().window_open);
    assert_eq!(w.island.closed(), vec!["prompter".to_owned()]);

    w.fake.click(&page(), "打开提词器设置");
    assert_eq!(w.island.settings_asked(), vec![String::new()]);

    let mut hide = BTreeMap::new();
    hide.insert("showInBar".to_owned(), json!(false));
    w.fake.change_settings(hide);
    assert!(w.fake.trail("bar").is_none());
}

#[test]
fn playback_resets_across_restart_while_scripts_persist() {
    let fs = std::sync::Arc::new(crate::world::FaultyFs::default());
    let mut w = Builder::new().locale("en").fs(fs.clone()).start();
    w.fake.click(&settings(), "New script");
    w.fake.type_into(&settings(), TITLE_INPUT, "Persisted Talk");
    w.fake.type_into(&settings(), BODY_INPUT, "Line one\nLine two\nLine three");
    w.fake.click(&settings(), "Save");
    w.fake.click(&page(), "Play");
    w.fake.pass(1_500);
    assert!(w.fake.plugin().playback.playing);
    let saved_state = w.fake.stop();

    let w2 = Builder::new().locale("en").fs(fs).state(saved_state).start();
    assert!(!w2.fake.plugin().playback.playing);
    assert_eq!(w2.fake.plugin().playback.position_ms, 0);
    assert_eq!(w2.fake.plugin().active_script().expect("active").title, "Persisted Talk");
}

#[test]
fn switching_scripts_stops_and_resets_playback_and_short_script_shows_no_scroll() {
    let payload = json!({
        "scripts": [
            { "id": "long", "title": "Long Talk", "body": teleprompter::model::sample_scripts(false, FIXED_NOW)[0].body, "updatedAt": FIXED_NOW },
            { "id": "short", "title": "Short Line", "body": "Just one brief greeting.", "updatedAt": FIXED_NOW }
        ],
        "activeId": "long"
    })
    .to_string();
    let fs = std::sync::Arc::new(crate::world::FaultyFs::default());
    fs.inner.put(OWN_SCRIPTS, payload.into_bytes());
    let mut w = Builder::new().locale("en").fs(fs).start();

    w.fake.click(&page(), "Play");
    w.fake.pass(2_000);
    assert!(w.fake.plugin().playback.playing);

    w.fake.act(
        &page(),
        UserAct::new(Action::of(&Act::SelectPicked)).with_value(Some(json!("short"))),
    );
    assert!(!w.fake.plugin().playback.playing);
    assert_eq!(w.fake.plugin().playback.position_ms, 0);
    assert!(w.fake.texts(&page()).iter().any(|t| t == "No scrolling"));
    assert_eq!(w.fake.plugin().playback.playhead(FIXED_NOW, 0, false), Playhead::At(0));
}

#[test]
fn audit_all_surfaces_in_both_locales() {
    for locale in LOCALES {
        let mut w = Builder::new().locale(locale).setting("showInBar", true).start();
        w.fake.audit(&page());
        w.fake.audit(&settings());
        w.fake.audit(&window());
        w.fake.audit(&bar());

        let play_label = if locale == "zh-CN" { "播放" } else { "Play" };
        w.fake.click(&page(), play_label);
        w.fake.audit(&page());
        w.fake.audit(&window());
        w.fake.audit(&bar());

        w.fake.show(&window());
        w.fake.audit(&page());
        w.fake.hide(&window());

        let manage_label = if locale == "zh-CN" { "管理讲稿" } else { "Manage scripts" };
        w.fake.click(&page(), manage_label);
        w.fake.audit(&page());

        let add_label = if locale == "zh-CN" { "新建讲稿" } else { "New script" };
        w.fake.click(&page(), add_label);
        w.fake.audit(&page());

        let cancel_label = if locale == "zh-CN" { "取消" } else { "Cancel" };
        w.fake.click(&page(), cancel_label);
        let back_label = if locale == "zh-CN" { "返回提词" } else { "Back to prompter" };
        w.fake.click(&page(), back_label);

        let mut cd = BTreeMap::new();
        cd.insert("countdownSec".to_owned(), json!(3));
        w.fake.change_settings(cd);
        w.fake.command("reset");
        w.fake.click(&page(), play_label);
        w.fake.audit(&page());
    }
}

#[test]
fn audit_empty_and_unreadable_states_in_both_locales() {
    for locale in LOCALES {
        let fs = std::sync::Arc::new(crate::world::FaultyFs::default());
        fs.inner.put(OWN_SCRIPTS, br#"{"scripts":[],"activeId":null}"#.to_vec());
        let mut w = Builder::new().locale(locale).fs(fs).start();
        w.fake.audit(&page());
        w.fake.audit(&settings());
        w.fake.audit(&window());

        let broken_fs = std::sync::Arc::new(crate::world::FaultyFs::default());
        broken_fs.set_fail_reads(Some(fuyu_plugin::Failure::new("io", "disk busy")));
        let mut w2 = Builder::new().locale(locale).fs(broken_fs).start();
        w2.fake.audit(&page());
        w2.fake.audit(&settings());
    }
}

#[test]
fn the_island_page_is_tall_enough_for_the_play_controls() {
    let cargo = include_str!("../Cargo.toml");
    let page = cargo.lines().find(|line| line.contains("island.page/v2")).unwrap();
    let height = page.split("height = ").nth(1).unwrap();
    let height: u32 = height.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap();
    assert!(height >= 400, "{height}");
}

#[test]
fn the_icon_is_an_outline_the_island_can_tint() {
    let icon = include_str!("../assets/icon.svg");
    assert!(icon.contains("stroke=\"currentColor\""));
    assert!(!icon.contains("<rect"));
}

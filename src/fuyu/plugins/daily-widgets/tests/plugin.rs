use std::sync::Arc;

use daily_widgets::{
    Act, BOUNDARY_TIMER, DailyWidgets, MINUTE_TIMER, WIDGET_HABITS, WIDGET_NOTE, WIDGET_STREAK,
    WIDGET_SUN, WIDGET_TODAY, WIDGET_WATER, WIDGET_YEAR,
};
use fuyu_plugin::api::{Edit, Frame, Inbound, Outbound, UserAct, read_batch};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{Action, ChartKind, Clock, EmptyKind, Node, ProgressStyle, check};
use fuyu_plugin::{Plugin, Point, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, Now, TimerV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};

const CARGO: &str = include_str!("../Cargo.toml");
const NOW: u64 = 1_800_000_000_000;
const HOUR_MS: u64 = 3_600_000;
const DAY_MS: u64 = 86_400_000;

const ALL_WIDGETS: [&str; 7] = [
    WIDGET_TODAY,
    WIDGET_WATER,
    WIDGET_HABITS,
    WIDGET_STREAK,
    WIDGET_NOTE,
    WIDGET_SUN,
    WIDGET_YEAR,
];

fn surface(id: &str) -> Surface {
    Surface::new(Point::Widget, id)
}

fn world(locale: &str, at: u64) -> (Fake<DailyWidgets>, Arc<FakeTimer>) {
    let timer = Arc::new(FakeTimer::default());
    let legacy = Arc::new(FakeLegacy::default());
    let fake = Fake::<DailyWidgets>::new()
        .manifest(CARGO)
        .locale(locale)
        .at(at)
        .serve::<TimerV1>(timer.clone())
        .serve::<LegacyV1>(legacy)
        .start();
    (fake, timer)
}

fn shows(fake: &mut Fake<DailyWidgets>, id: &str, needle: &str) -> bool {
    fake.texts(&surface(id))
        .iter()
        .any(|text| text.contains(needle))
}

fn render_at_frame(plugin: &DailyWidgets, locale: &str, id: &str, width: u32, height: u32) -> Node {
    let mut runtime = fuyu_plugin::Runtime::<DailyWidgets>::default();
    runtime.set_clock(NOW);
    let state = serde_json::value::RawValue::from_string(
        serde_json::to_string(plugin).expect("serialize"),
    )
    .expect("raw");
    let start = Inbound::Start(Box::new(fuyu_plugin::api::Start::new(1)
        .with_protocol(fuyu_plugin::api::PROTOCOL)
        .with_settings(Default::default())
        .with_state(Some(state))
        .with_memory(None)
        .with_locale(locale.to_owned())
        .with_utc_offset_min(480)
        .with_data_dir(String::new())
        .with_system("windows".to_owned())));
    let wire = serde_json::to_vec(&[start]).expect("wire");
    let _ = runtime.turn(read_batch(&wire));

    let ask = Inbound::Render {
        id: 2,
        surface: surface(id),
        frame: Frame::new(width, height, true),
    };
    let wire = serde_json::to_vec(&[ask]).expect("wire");
    let out = runtime.turn(read_batch(&wire));
    let body = out
        .into_iter()
        .find_map(|msg| match msg {
            Outbound::Done { id: 2, body } => Some(body),
            _ => None,
        })
        .expect("render answer");
    let node: Node = serde_json::from_str(body.get()).expect("node json");
    check(&node).expect("valid framed tree");
    node
}

fn has_live_clock(node: &Node) -> bool {
    match node {
        Node::TimeText(timed) => matches!(timed.clock, Clock::Now { .. }),
        Node::Stack(stack) => stack.children.iter().any(has_live_clock),
        _ => false,
    }
}

fn has_heat_chart(node: &Node) -> bool {
    match node {
        Node::Chart(chart) => {
            chart.kind == ChartKind::Heat
                && chart.series.first().map_or(0, |s| s.values.len()) == 35
        }
        Node::Stack(stack) => stack.children.iter().any(has_heat_chart),
        _ => false,
    }
}

fn has_twelve_cells(node: &Node) -> bool {
    match node {
        Node::Progress(bar) => bar.style == ProgressStyle::Cells(12),
        Node::Stack(stack) => stack.children.iter().any(has_twelve_cells),
        _ => false,
    }
}

fn count_buttons(node: &Node) -> usize {
    match node {
        Node::Button(_) => 1,
        Node::Stack(stack) => stack.children.iter().map(count_buttons).sum(),
        _ => 0,
    }
}

#[test]
fn texts_and_all_seven_widgets_render_in_chinese_english_wide_and_narrow_frames() {
    assert_texts(DailyWidgets::TEXT);
    for locale in ["zh-CN", "en"] {
        let (mut fake, _) = world(locale, NOW);
        for id in ALL_WIDGETS {
            let _ = fake.render(&surface(id));
            assert!(!fake.texts(&surface(id)).is_empty(), "{locale} {id}");
            for (width, height) in [(96, 98), (150, 98), (224, 98), (224, 226)] {
                let _ = render_at_frame(fake.plugin(), locale, id, width, height);
            }
        }
    }

    let (zh, _) = world("zh-CN", NOW);
    let wide_habits = render_at_frame(zh.plugin(), "zh-CN", WIDGET_HABITS, 464, 98);
    let narrow_habits = render_at_frame(zh.plugin(), "zh-CN", WIDGET_HABITS, 96, 98);
    assert!(count_buttons(&wide_habits) >= 22);
    assert_eq!(count_buttons(&narrow_habits), 4);

    let (mut en, _) = world("en", NOW);
    assert!(shows(&mut en, WIDGET_TODAY, "Stay focused this afternoon"));
    assert!(shows(&mut en, WIDGET_WATER, "No water logged yet"));
    assert!(shows(&mut en, WIDGET_HABITS, "Read"));
    assert!(shows(&mut en, WIDGET_STREAK, "0 days"));
    assert!(shows(&mut en, WIDGET_SUN, "Approx."));
    assert!(shows(&mut en, WIDGET_YEAR, "351d left"));
}

#[test]
fn today_widget_uses_host_clock_and_updates_greetings_and_summary() {
    let cases = [
        (NOW - 14 * HOUR_MS, "夜深啦，早点休息"),
        (NOW - 8 * HOUR_MS, "早上好，今天也顺利"),
        (NOW - 4 * HOUR_MS, "记得吃午饭"),
        (NOW, "下午也要专注"),
        (NOW + 4 * HOUR_MS, "辛苦了，放松一下"),
    ];
    for (at, expected) in cases {
        let (mut fake, _) = world("zh-CN", at);
        let tree = fake.render(&surface(WIDGET_TODAY));
        assert!(has_live_clock(&tree));
        assert!(shows(&mut fake, WIDGET_TODAY, expected), "{expected}");
    }

    let (mut fake, _) = world("zh-CN", NOW);
    assert!(shows(&mut fake, WIDGET_TODAY, "1月15日 周五"));
    assert!(shows(&mut fake, WIDGET_TODAY, "喝了 0/8 杯水 · 习惯完成 0/3"));
    fake.click(&surface(WIDGET_WATER), "喝了一杯");
    fake.click(&surface(WIDGET_STREAK), "今天打卡");
    assert!(shows(
        &mut fake,
        WIDGET_TODAY,
        "喝了 1/8 杯水 · 习惯 0/3 · 连续 1 天"
    ));
}

#[test]
fn water_widget_logs_cups_undoes_caps_at_twenty_and_cycles_goals() {
    let (mut fake, _) = world("zh-CN", NOW);
    let water = surface(WIDGET_WATER);

    assert!(shows(&mut fake, WIDGET_WATER, "0/8"));
    assert!(shows(&mut fake, WIDGET_WATER, "今天还没喝水"));

    fake.click(&water, "喝了一杯");
    assert!(shows(&mut fake, WIDGET_WATER, "1/8"));
    assert!(!shows(&mut fake, WIDGET_WATER, "今天还没喝水"));

    fake.click(&water, "撤销一杯");
    assert!(shows(&mut fake, WIDGET_WATER, "0/8"));
    assert!(shows(&mut fake, WIDGET_WATER, "今天还没喝水"));

    fake.click(&water, "每天 8 杯，点一下换目标");
    assert!(shows(&mut fake, WIDGET_WATER, "0/10"));
    fake.click(&water, "每天 10 杯，点一下换目标");
    assert!(shows(&mut fake, WIDGET_WATER, "0/12"));
    fake.click(&water, "每天 12 杯，点一下换目标");
    assert!(shows(&mut fake, WIDGET_WATER, "0/6"));

    for _ in 0..6 {
        fake.click(&water, "喝了一杯");
    }
    assert!(shows(&mut fake, WIDGET_WATER, "6/6"));
    assert!(shows(&mut fake, WIDGET_WATER, "今日饮水已达标"));

    for _ in 6..20 {
        fake.click(&water, "喝了一杯");
    }
    fake.act(&water, UserAct::new(Action::of(&Act::AddCup)));
    assert_eq!(fake.plugin().water.get("2027-01-15"), Some(&20));
}

#[test]
fn habits_widget_toggles_past_days_blocks_future_and_edits_in_place() {
    let (mut fake, _) = world("zh-CN", NOW);
    let habits = surface(WIDGET_HABITS);
    fake.show(&habits);

    assert!(shows(&mut fake, WIDGET_HABITS, "本周还没有打卡记录"));
    fake.click(&habits, "周一 阅读");
    fake.click(&habits, "周五 早睡");
    assert!(!shows(&mut fake, WIDGET_HABITS, "本周还没有打卡记录"));
    assert_eq!(fake.plugin().habits.get("2027-01-11"), Some(&vec![0]));
    assert_eq!(fake.plugin().habits.get("2027-01-15"), Some(&vec![2]));

    fake.act(
        &habits,
        UserAct::new(Action::of(&Act::ToggleHabit {
                day: "2027-01-16".into(),
                habit: 0,
            })),
    );
    assert!(!fake.plugin().habits.contains_key("2027-01-16"));

    fake.click(&habits, "编辑");
    fake.click(&habits, "添加习惯");
    assert_eq!(fake.plugin().habit_names.as_ref().map(Vec::len), Some(4));

    fake.act(
        &habits,
        UserAct::new(Action::of(&Act::AddHabit)),
    );
    assert!(shows(&mut fake, WIDGET_HABITS, "最多添加 4 个习惯"));

    let too_long = "一二三四五六七八九十甲乙丙丁戊己庚辛";
    fake.type_into(&habits, "habit-3", too_long);
    assert!(shows(&mut fake, WIDGET_HABITS, "习惯名称最多 16 个字"));
    assert_eq!(
        fake.plugin().habit_names.as_ref().unwrap()[3].chars().count(),
        16
    );
    assert!(
        fake.take_edits()
            .iter()
            .any(|(_, key, edit)| key == "habit-3" && matches!(edit, Edit::Set(_)))
    );

    fake.type_into(&habits, "habit-3", "   ");
    fake.click(&habits, "完成");
    assert!(shows(&mut fake, WIDGET_HABITS, "习惯 4"));

    fake.click(&habits, "编辑");
    fake.submit(&habits, "habit-3", "冥想");
    assert!(!fake.plugin().screen.editing_habits);
    assert!(shows(&mut fake, WIDGET_HABITS, "冥想"));

    fake.click(&habits, "编辑");
    fake.click(&habits, "删除 运动");
    assert_eq!(fake.plugin().habits.get("2027-01-15"), Some(&vec![1]));
    fake.click(&habits, "删除 早睡");
    fake.click(&habits, "删除 冥想");
    assert_eq!(fake.plugin().habit_names.as_ref().map(Vec::len), Some(1));

    fake.act(
        &habits,
        UserAct::new(Action::of(&Act::RemoveHabit(0))),
    );
    assert!(shows(&mut fake, WIDGET_HABITS, "至少保留 1 个习惯"));

    fake.hide(&habits);
    assert!(!fake.plugin().screen.editing_habits);
}

#[test]
fn streak_widget_toggles_today_renders_heatmap_and_handles_english_plurals() {
    let (mut zh, _) = world("zh-CN", NOW);
    let streak = surface(WIDGET_STREAK);
    assert!(shows(&mut zh, WIDGET_STREAK, "从今天开始连续打卡"));
    assert!(shows(&mut zh, WIDGET_STREAK, "0 天"));
    assert!(has_heat_chart(&zh.render(&streak)));

    zh.click(&streak, "今天打卡");
    assert!(shows(&mut zh, WIDGET_STREAK, "1 天"));
    assert!(shows(&mut zh, WIDGET_STREAK, "今天已打卡"));

    zh.click(&streak, "今天打卡");
    assert!(shows(&mut zh, WIDGET_STREAK, "0 天"));

    let (mut en, _) = world("en", NOW);
    assert!(shows(&mut en, WIDGET_STREAK, "0 days"));
    en.click(&streak, "Check in today");
    assert!(shows(&mut en, WIDGET_STREAK, "1 day"));
    assert!(!shows(&mut en, WIDGET_STREAK, "1 days"));
}

#[test]
fn note_widget_saves_truncates_at_two_thousand_chars_and_confirms_clear() {
    let (mut fake, _) = world("zh-CN", NOW);
    let note = surface(WIDGET_NOTE);

    assert!(shows(&mut fake, WIDGET_NOTE, "还没有便签内容"));
    fake.type_into(&note, "note", "买牛奶和咖啡豆");
    assert_eq!(fake.plugin().note, "买牛奶和咖啡豆");
    assert!(!shows(&mut fake, WIDGET_NOTE, "还没有便签内容"));

    let over = "记".repeat(2005);
    fake.type_into(&note, "note", &over);
    assert_eq!(fake.plugin().note.chars().count(), 2000);
    assert!(shows(&mut fake, WIDGET_NOTE, "便签最多 2000 个字"));
    assert!(shows(&mut fake, WIDGET_NOTE, "2000/2000"));
    assert!(
        fake.take_edits()
            .iter()
            .any(|(_, key, edit)| key == "note" && matches!(edit, Edit::Set(_)))
    );

    fake.click(&note, "清空便签");
    assert_eq!(fake.asking(&note), ["确定清空？"]);
    assert!(!fake.plugin().note.is_empty());
    fake.click(&note, "确定清空？");
    assert!(fake.plugin().note.is_empty());
    assert!(
        fake.take_edits()
            .iter()
            .any(|(_, key, edit)| key == "note" && matches!(edit, Edit::Clear))
    );
}

#[test]
fn a_note_that_was_not_saved_says_so_until_it_is() {
    for (locale, words) in LOCALES.into_iter().zip(["没存上", "Not saved"]) {
        let (mut fake, _) = world(locale, NOW);
        fake.type_into(&surface(WIDGET_NOTE), "note", "milk");
        assert!(!shows(&mut fake, WIDGET_NOTE, words));
        fake.state_saved(false);
        assert!(shows(&mut fake, WIDGET_NOTE, words));
        fake.audit(&surface(WIDGET_NOTE));
        fake.state_saved(true);
        assert!(!shows(&mut fake, WIDGET_NOTE, words));
        fake.state_saved(false);
        assert!(!fake.stop().to_string().contains("unsaved"));
    }
}

#[test]
fn sun_and_year_widgets_update_cities_cells_and_visibility_gated_timers() {
    let (mut fake, timer) = world("zh-CN", NOW);
    let sun = surface(WIDGET_SUN);
    let year = surface(WIDGET_YEAR);

    assert!(timer.set_ids().contains(&BOUNDARY_TIMER.to_owned()));
    assert!(!timer.set_ids().contains(&MINUTE_TIMER.to_owned()));

    fake.show(&sun);
    assert!(timer.set_ids().contains(&MINUTE_TIMER.to_owned()));
    fake.show(&year);
    fake.hide(&sun);
    assert!(timer.set_ids().contains(&MINUTE_TIMER.to_owned()));
    fake.hide(&year);
    assert!(!timer.set_ids().contains(&MINUTE_TIMER.to_owned()));

    assert!(shows(&mut fake, WIDGET_SUN, "估算"));
    fake.pick(&sun, "选择城市", "东京");
    assert_eq!(fake.plugin().sun_city.as_deref(), Some("tokyo"));
    assert!(shows(&mut fake, WIDGET_SUN, "东京"));

    fake.pick(&sun, "选择城市", "跟随系统时区");
    assert_eq!(fake.plugin().sun_city, None);
    assert!(shows(&mut fake, WIDGET_SUN, "估算"));

    let year_tree = fake.render(&year);
    assert!(has_twelve_cells(&year_tree));
    assert!(shows(&mut fake, WIDGET_YEAR, "2027"));
    assert!(shows(&mut fake, WIDGET_YEAR, "还剩 351 天"));
}

#[test]
fn midnight_rollover_timezone_change_unknown_surface_and_restart_work() {
    let (mut fake, timer) = world("zh-CN", NOW);
    fake.click(&surface(WIDGET_WATER), "喝了一杯");
    fake.click(&surface(WIDGET_STREAK), "今天打卡");
    assert_eq!(fake.plugin().water.get("2027-01-15"), Some(&1));

    fake.pass(80 * DAY_MS);
    let due = Due::new(BOUNDARY_TIMER.into(), 1, 0, 0).with_missed(false);
    fake.emit(TimerV1::due(), &due);
    assert!(!fake.plugin().water.contains_key("2027-01-15"));
    assert!(fake.plugin().checkins.contains("2027-01-15"));
    assert!(timer.set_ids().contains(&BOUNDARY_TIMER.to_owned()));

    let (mut tz_fake, _) = world("zh-CN", 1_799_942_400_000);
    assert!(shows(&mut tz_fake, WIDGET_TODAY, "1月15日"));
    tz_fake.emit(
        TimerV1::clock(),
        &Now::new(1_799_942_400_000, -300),
    );
    assert!(shows(&mut tz_fake, WIDGET_TODAY, "1月14日"));

    let unknown = fake.render(&surface("no-such-card"));
    assert!(matches!(
        unknown,
        Node::Empty(ref empty) if empty.kind == EmptyKind::Failed
    ));

    fake.type_into(&surface(WIDGET_NOTE), "note", "重启后还在");
    let saved = fake.stop();
    let mut restarted = Fake::<DailyWidgets>::new()
        .manifest(CARGO)
        .at(NOW + 80 * DAY_MS)
        .state(saved)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    assert!(shows(&mut restarted, WIDGET_NOTE, "重启后还在"));
    assert!(restarted.plugin().checkins.contains("2027-01-15"));
}

#[test]
fn every_state_of_every_card_passes_the_shared_checks() {
    for locale in LOCALES {
        let (mut fake, _) = world(locale, NOW);
        for id in ALL_WIDGETS {
            fake.audit(&surface(id));
        }
        for act in [
            Act::AddCup,
            Act::ToggleCheckin,
            Act::ToggleHabit { day: "2027-01-15".into(), habit: 0 },
            Act::EditHabits(true),
            Act::AddHabit,
            Act::AddHabit,
            Act::PickSunCity(Some("tokyo".into())),
        ] {
            fake.act(&surface(WIDGET_HABITS), UserAct::new(Action::of(&act)));
        }
        fake.type_into(&surface(WIDGET_NOTE), "note", &"a".repeat(2001));
        for id in ALL_WIDGETS {
            fake.audit(&surface(id));
        }

        let legacy = Arc::new(FakeLegacy::default());
        legacy.set_incomplete(true);
        let mut broken = Fake::<DailyWidgets>::new()
            .manifest(CARGO)
            .locale(locale)
            .at(NOW)
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .serve::<LegacyV1>(legacy)
            .start();
        for id in ALL_WIDGETS {
            broken.audit(&surface(id));
        }
    }
}

#[test]
fn a_narrow_english_card_leaves_out_a_title_it_would_cut_short() {
    for (id, title) in [(WIDGET_WATER, "Water"), (WIDGET_STREAK, "Check-in")] {
        let (en, _) = world("en", NOW);
        let heading = format!("text: \"{title}\"");
        let wide = format!("{:?}", render_at_frame(en.plugin(), "en", id, 224, 98));
        let narrow = format!("{:?}", render_at_frame(en.plugin(), "en", id, 96, 98));
        assert!(wide.contains(&heading), "{wide}");
        assert!(!narrow.contains(&format!("{heading}, bold: true")), "{narrow}");
    }
}

fn picker_shares_a_row_with_a_time(node: &Node) -> bool {
    let Node::Stack(stack) = node else { return false };
    let picker = stack.children.iter().any(|child| matches!(child, Node::Menu(_)));
    let time = stack
        .children
        .iter()
        .any(|child| matches!(child, Node::Text(words) if words.spans.iter().any(|span| span.text.contains(':'))));
    (picker && time) || stack.children.iter().any(picker_shares_a_row_with_a_time)
}

#[test]
fn small_cards_keep_their_action_and_times_in_view() {
    let (fake, _) = world("zh-CN", NOW);
    let small = |id| render_at_frame(fake.plugin(), "zh-CN", id, 96, 98);
    let streak = small(WIDGET_STREAK);
    assert!(!has_heat_chart(&streak));
    assert_eq!(count_buttons(&streak), 1);
    assert!(has_heat_chart(&render_at_frame(fake.plugin(), "zh-CN", WIDGET_STREAK, 96, 226)));
    assert!(!picker_shares_a_row_with_a_time(&small(WIDGET_SUN)));
}

#[test]
fn a_short_narrow_habits_card_names_each_habit() {
    let (fake, _) = world("zh-CN", NOW);
    let card = render_at_frame(fake.plugin(), "zh-CN", WIDGET_HABITS, 224, 98);
    assert_eq!(count_buttons(&card), 4);
    assert!(format!("{card:?}").contains("label: \"阅读\""));
}

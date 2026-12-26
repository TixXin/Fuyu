mod support;

use std::collections::BTreeMap;

use agent_cost::{AgentCost, BANNER_BUDGET, PAGE_MAIN};
use fuyu_plugin::{
    Closed, Failure, Frame, Node, Plugin, Point, Runtime, Surface,
    api::{Inbound, Outbound, PROTOCOL, Start, raw, read_batch},
    fake::assert_texts,
    view::{ChartKind, check},
};
use fuyu_system_base::timer::{Due, Now, TimerV1};
use fuyu_system_net::net::{Chunk, Validators};
use serde_json::{Value, json};

use crate::support::{
    CARGO_TOML, HOME_DIR, NOW_MS, World, choose_select, claude_line, codex_last_line, codex_turn,
    main_page, switch_tab,
};

fn find_chart(node: &Node, kind: ChartKind) -> Option<&fuyu_plugin::view::Chart> {
    match node {
        Node::Chart(chart) if chart.kind == kind => Some(chart),
        Node::Stack(stack) => stack.children.iter().find_map(|child| find_chart(child, kind)),
        _ => None,
    }
}

fn find_table<'a>(node: &'a Node, id: &str) -> Option<&'a fuyu_plugin::view::Table> {
    match node {
        Node::Table(table) if table.id == id => Some(table),
        Node::Stack(stack) => stack.children.iter().find_map(|child| find_table(child, id)),
        _ => None,
    }
}

#[test]
fn bilingual_texts_have_identical_keys() {
    assert_texts(AgentCost::TEXT);
}

#[test]
fn a_compressed_codex_archive_is_said_to_be_missing_from_the_sums() {
    for (locale, words) in [("zh", "压缩过的 Codex 旧记录还读不了"), ("en", "Compressed Codex records cannot be read yet")] {
        let mut world = World::new();
        world.locale = locale.to_owned();
        let without = world.start(NOW_MS).texts(&main_page()).join(" | ");
        assert!(!without.contains(words), "{without}");
        world.put_file(
            &format!("{HOME_DIR}/.codex/archived_sessions/rollout-2027-01-14-aaaaaaaa-1111-2222-3333-444444444444.jsonl.zst"),
            b"compressed".to_vec(),
            NOW_MS - 3_600_000,
        );
        let with = world.start(NOW_MS).texts(&main_page()).join(" | ");
        assert!(with.contains(words), "{with}");
    }
}

#[test]
fn empty_all_off_failed_retry_db_reset_and_write_retry_states_render_in_zh_and_en() {
    let mut world = World::new();
    let mut fake = world.start(NOW_MS);
    let empty_zh = fake.texts(&main_page()).join(" | ");
    assert!(empty_zh.contains("还没有花费或 Token 记录"), "{empty_zh}");

    fake.change_settings(BTreeMap::from([
        ("claude".to_owned(), Value::Bool(false)),
        ("codex".to_owned(), Value::Bool(false)),
    ]));
    let off_zh = fake.texts(&main_page()).join(" | ");
    assert!(
        off_zh.contains("来源都关着") && off_zh.contains("在插件设置里打开 Claude Code 或 Codex"),
        "{off_zh}"
    );
    drop(fake);

    world.locale = "en".to_owned();
    world.settings.insert("claude".to_owned(), Value::Bool(false));
    world.settings.insert("codex".to_owned(), Value::Bool(false));
    let mut fake_en = world.start(NOW_MS);
    let off_en = fake_en.texts(&main_page()).join(" | ");
    assert!(
        off_en.contains("Every source is turned off")
            && off_en.contains("Turn on Claude Code or Codex in the plugin settings"),
        "{off_en}"
    );
    drop(fake_en);

    let fail_world = World::new();
    fail_world
        .scan
        .set_fail(Some(Failure::new("io", "disk temporarily locked")));
    let mut failed_fake = fail_world.start(NOW_MS);
    let failed_texts = failed_fake.texts(&main_page()).join(" | ");
    assert!(
        failed_texts.contains("暂时读不到本地记录")
            && failed_texts.contains("disk temporarily locked"),
        "{failed_texts}"
    );

    fail_world.scan.set_fail(None);
    fail_world.put_file(
        &format!("{HOME_DIR}/.claude/projects/app/s.jsonl"),
        format!(
            "{}\n",
            claude_line(
                "2027-01-15T02:00:00Z",
                "claude-sonnet-4-5",
                "E:/work/app",
                [100_000, 20_000, 0, 0],
                "ok1"
            )
        ),
        NOW_MS - 1_000,
    );
    failed_fake.click(&main_page(), "重试");
    let recovered = failed_fake.texts(&main_page()).join(" | ");
    assert!(recovered.contains("$0.60"), "{recovered}");
    assert!(!recovered.contains("暂时读不到本地记录"), "{recovered}");

    let damaged_world = World::new();
    damaged_world.db.set_damaged_aside(Some("cost.db.corrupt"));
    damaged_world.db.set_fail_writes(true);
    damaged_world.put_file(
        &format!("{HOME_DIR}/.claude/projects/app/s.jsonl"),
        format!(
            "{}\n",
            claude_line(
                "2027-01-15T02:00:00Z",
                "claude-sonnet-4-5",
                "E:/work/app",
                [100_000, 20_000, 0, 0],
                "w1"
            )
        ),
        NOW_MS - 1_000,
    );
    let mut db_fake = damaged_world.start(NOW_MS);
    let warn_texts = db_fake.texts(&main_page()).join(" | ");
    assert!(warn_texts.contains("旧统计库已损坏"), "{warn_texts}");
    assert!(warn_texts.contains("统计结果暂时没存进数据库"), "{warn_texts}");
    assert_eq!(damaged_world.timer.set_for("save-retry"), Some(10_000));

    damaged_world.db.set_fail_writes(false);
    db_fake.emit(
        TimerV1::due(),
        &Due {
            id: "save-retry".to_owned(),
            seq: 1,
            due_ms: 0,
            fired_ms: 0,
            missed: false,
        },
    );
    let cleared = db_fake.texts(&main_page()).join(" | ");
    assert!(!cleared.contains("统计结果暂时没存进数据库"), "{cleared}");
    assert!(damaged_world.db.file_count() >= 1);
}

#[test]
fn spend_and_tokens_views_support_dimensions_sorting_resizing_litellm_and_heatmap_pick() {
    let mut world = World::new();
    world.queue_prices_json(
        &json!({
            "claude-sonnet-4-5": {
                "input_cost_per_token": 0.00001,
                "output_cost_per_token": 0.00002
            },
            "gpt-5": {
                "input_cost_per_token": 0.000005,
                "output_cost_per_token": 0.00001
            }
        })
        .to_string(),
    );

    let mut claude_lines = String::new();
    for idx in 1..=10 {
        claude_lines.push_str(&claude_line(
            "2027-01-15T03:00:00Z",
            "claude-sonnet-4-5",
            &format!("E:/work/proj-{idx:02}"),
            [(idx as u64) * 10_000, 5_000, 0, 0],
            &format!("p_{idx}"),
        ));
        claude_lines.push('\n');
    }
    claude_lines.push_str(&claude_line(
        "2027-01-15T03:10:00Z",
        "private-unpriced-v1",
        "E:/work/proj-01",
        [5_000, 1_000, 0, 0],
        "unpriced_1",
    ));
    claude_lines.push('\n');
    claude_lines.push_str(&claude_line(
        "2027-01-13T03:00:00Z",
        "claude-sonnet-4-5",
        "E:/work/proj-10",
        [50_000, 25_000, 0, 0],
        "earlier_week",
    ));
    claude_lines.push('\n');

    world.put_file(
        &format!("{HOME_DIR}/.claude/projects/all/main.jsonl"),
        claude_lines,
        NOW_MS - 5_000,
    );
    world.put_file(
        &format!("{HOME_DIR}/.codex/sessions/2027/01/15/rollout-2027-01-15-aaaaaaaa-1111-2222-3333-444444444444.jsonl"),
        format!(
            "{}\n{}\n",
            codex_turn("2027-01-15T04:00:00Z", "gpt-5", "E:/work/proj-10"),
            codex_last_line("2027-01-15T04:01:00Z", 40_000, 0, 0, 10_000)
        ),
        NOW_MS - 4_000,
    );

    let mut fake = world.start(NOW_MS);
    let page = main_page();
    let overview_zh = fake.texts(&page).join(" | ");
    assert!(overview_zh.contains("Claude Code") && overview_zh.contains("Codex"), "{overview_zh}");
    assert!(overview_zh.contains("private-unpriced-v1"), "{overview_zh}");
    assert!(overview_zh.contains("价格表 2027-01-15 从 LiteLLM 更新"), "{overview_zh}");

    choose_select(&mut fake, &page, "拆分维度", "project");
    choose_select(&mut fake, &page, "统计周期", "week");
    let project_texts = fake.texts(&page).join(" | ");
    assert!(project_texts.contains("proj-10"), "{project_texts}");
    assert!(project_texts.contains("其余 2 项"), "{project_texts}");

    fake.sort(&page, "cost-breakdown", "today", true);
    fake.resize(&page, "cost-breakdown", "name", Some(220.0));
    let rendered = fake.render(&page);
    let table = find_table(&rendered, "cost-breakdown").expect("breakdown table");
    assert_eq!(table.sort.as_ref().map(|s| s.column.as_str()), Some("today"));
    assert_eq!(table.columns[0].wide, Some(220.0));
    fake.resize(&page, "cost-breakdown", "name", None);
    let rendered_reset = fake.render(&page);
    assert_eq!(
        find_table(&rendered_reset, "cost-breakdown").expect("table").columns[0].wide,
        None
    );

    choose_select(&mut fake, &page, "拆分维度", "model");
    let model_texts = fake.texts(&page).join(" | ");
    assert!(
        model_texts.contains("claude-sonnet-4-5") && model_texts.contains("gpt-5"),
        "{model_texts}"
    );

    switch_tab(&mut fake, &page, "tokens");
    choose_select(&mut fake, &page, "占比时间范围", "1W");
    let tokens_zh = fake.texts(&page).join(" | ");
    assert!(tokens_zh.contains("Token 概览"), "{tokens_zh}");
    assert!(tokens_zh.contains("活动热力图"), "{tokens_zh}");
    assert!(tokens_zh.contains("2027-01-15 ·"), "{tokens_zh}");

    let heat_tree = fake.render(&page);
    let heat = find_chart(&heat_tree, ChartKind::Heat).expect("heatmap chart");
    let jan13_idx = heat
        .labels
        .iter()
        .position(|label| label == "2027-01-13")
        .expect("2027-01-13 in heatmap");
    fake.pick_point(&page, "活动热力图", jan13_idx);
    let picked_texts = fake.texts(&page).join(" | ");
    assert!(picked_texts.contains("2027-01-13 · 75K tokens"), "{picked_texts}");

    let saved = fake.stop();
    world.saved_state = Some(saved);
    world.locale = "en".to_owned();
    let mut fake_en = world.start(NOW_MS + 30_000);
    let en_tokens = fake_en.texts(&page).join(" | ");
    assert!(
        en_tokens.contains("Token overview") && en_tokens.contains("2027-01-13 · 75K tokens"),
        "{en_tokens}"
    );
    switch_tab(&mut fake_en, &page, "cost");
    let en_spend = fake_en.texts(&page).join(" | ");
    assert!(
        en_spend.contains("Today") && en_spend.contains("Prices updated from LiteLLM on 2027-01-15"),
        "{en_spend}"
    );
}

#[test]
fn budget_alerts_fire_once_rollback_on_handed_back_and_rearm_on_new_day_change_or_restart() {
    let mut world = World::new();
    world.settings.insert("dailyBudget".to_owned(), json!(1.0));
    world.settings.insert("weeklyBudget".to_owned(), json!(2.0));

    let log_path = format!("{HOME_DIR}/.claude/projects/b/s.jsonl");
    world.put_file(
        &log_path,
        format!(
            "{}\n",
            claude_line(
                "2027-01-15T02:00:00Z",
                "claude-sonnet-4-5",
                "E:/work/b",
                [200_000, 100_000, 0, 0],
                "b1"
            )
        ),
        NOW_MS - 2_000,
    );

    let mut fake = world.start(NOW_MS);
    let banner = fake.banner(BANNER_BUDGET).expect("initial budget banner");
    assert!(!banner.title.is_empty() && !banner.body.is_empty());

    fake.close_banner(BANNER_BUDGET, Closed::HandedBack);
    assert!(fake.banner(BANNER_BUDGET).is_none());

    fake.command("refresh");
    assert!(fake.banner(BANNER_BUDGET).is_some());

    fake.click(&Surface::new(Point::Banner, BANNER_BUDGET), "知道了");
    assert!(fake.banner(BANNER_BUDGET).is_none());

    fake.command("refresh");
    assert!(fake.banner(BANNER_BUDGET).is_none());

    fake.change_settings(BTreeMap::from([("dailyBudget".to_owned(), json!(1.5))]));
    assert!(fake.banner(BANNER_BUDGET).is_some());
    fake.close_banner(BANNER_BUDGET, Closed::Dismissed);

    fake.pass(86_400_000);
    world.put_file(
        &log_path,
        format!(
            "{}\n{}\n",
            claude_line(
                "2027-01-15T02:00:00Z",
                "claude-sonnet-4-5",
                "E:/work/b",
                [200_000, 100_000, 0, 0],
                "b1"
            ),
            claude_line(
                "2027-01-16T02:00:00Z",
                "claude-sonnet-4-5",
                "E:/work/b",
                [200_000, 100_000, 0, 0],
                "b2"
            )
        ),
        NOW_MS + 86_400_000 - 1_000,
    );
    fake.command("refresh");
    assert!(fake.banner(BANNER_BUDGET).is_some());
    fake.close_banner(BANNER_BUDGET, Closed::Dismissed);

    let kept = fake.in_memory().cloned();
    drop(fake);
    world.kept_memory = kept;
    world.settings.insert("dailyBudget".to_owned(), json!(1.5));
    let woken = world.start(NOW_MS + 86_400_000);
    assert!(woken.banner(BANNER_BUDGET).is_none(), "an idle stop must not alert twice");
    drop(woken);
    world.kept_memory = None;
    let after_quit = world.start(NOW_MS + 86_400_000);
    assert!(after_quit.banner(BANNER_BUDGET).is_some());
}

#[test]
fn auto_scan_throttles_to_10_minutes_manual_refresh_is_immediate_and_clock_updates_timezone() {
    let world = World::new();
    world.net.answer(vec![Chunk::Head {
        status: 500,
        url: agent_cost::prices::SOURCE.to_owned(),
        headers: Vec::new(),
        not_modified: false,
        validators: Validators::default(),
    }]);
    let mut fake = world.start(NOW_MS);
    assert_eq!(
        world.timer.set_for("prices"),
        Some(agent_cost::prices::RETRY_AFTER_MS as u64)
    );

    world.scan.reset_calls();
    fake.show(&main_page());
    assert_eq!(world.scan.tree_calls(), 0);

    fake.pass(5 * 60_000);
    fake.emit(
        TimerV1::due(),
        &Due {
            id: "tick".to_owned(),
            seq: 1,
            due_ms: 0,
            fired_ms: 0,
            missed: false,
        },
    );
    assert_eq!(world.scan.tree_calls(), 0);

    fake.click(&main_page(), "刷新");
    assert!(world.scan.tree_calls() > 0);

    world.scan.reset_calls();
    fake.pass(10 * 60_000 + 1_000);
    fake.emit(
        TimerV1::due(),
        &Due {
            id: "tick".to_owned(),
            seq: 2,
            due_ms: 0,
            fired_ms: 0,
            missed: false,
        },
    );
    assert!(world.scan.tree_calls() > 0);

    assert_eq!(fake.plugin().offset_min(&Default::default()), 0);
    fake.emit(
        TimerV1::clock(),
        &Now {
            unix_ms: NOW_MS as i64,
            utc_offset_minutes: -300,
        },
    );
    assert_eq!(fake.plugin().offset_min(&Default::default()), -300);
}

fn render_narrow(tab: &str) -> Node {
    let mut rt = Runtime::<AgentCost>::default();
    rt.set_clock(NOW_MS);
    let state = raw(&json!({ "tab": tab })).expect("raw state");
    let settings = BTreeMap::from([
        ("claude".to_owned(), Value::Bool(true)),
        ("codex".to_owned(), Value::Bool(true)),
        ("dailyBudget".to_owned(), json!(10)),
        ("weeklyBudget".to_owned(), json!(50)),
        ("autoRefreshPrices".to_owned(), Value::Bool(false)),
    ]);
    let mut out = rt.turn(vec![Ok(Inbound::Start(Box::new(Start {
        id: 1,
        protocol: PROTOCOL,
        settings,
        state: Some(state),
        memory: None,
        locale: "zh-CN".to_owned(),
        utc_offset_min: 480,
        data_dir: String::new(),
        system: "windows".to_owned(),
    })))]);

    for _ in 0..16 {
        let mut replies = Vec::new();
        for msg in out {
            let Outbound::Call {
                id,
                service,
                method,
                body,
                ..
            } = msg
            else {
                continue;
            };
            if service != "db/v1" {
                continue;
            }
            match method.as_str() {
                "open" => replies.push(Ok(Inbound::Done {
                    id,
                    body: raw(&json!({ "db": 1, "setAside": null })).expect("opened"),
                })),
                "transaction" => replies.push(Ok(Inbound::Done {
                    id,
                    body: raw(&json!([])).expect("tx"),
                })),
                "query" => {
                    let sql = body.get();
                    let page = if sql.contains("FROM files") {
                        let tracked = json!({
                            "source": "claude",
                            "offset": 100,
                            "size": 100,
                            "mtimeMs": NOW_MS,
                            "days": {
                                "2027-01-15": { "input": 50000, "output": 25000, "cacheWrite": 0, "cacheRead": 0 }
                            },
                            "recent": [{
                                "atMs": NOW_MS,
                                "model": "claude-sonnet-4-5",
                                "cwd": "E:/work/narrow-project-with-a-very-long-name",
                                "tokens": { "input": 50000, "output": 25000 }
                            }]
                        })
                        .to_string();
                        json!({
                            "columns": [],
                            "rows": [["C:/fake/s.jsonl", NOW_MS, tracked]]
                        })
                    } else if sql.contains("FROM meta") {
                        json!({
                            "columns": [],
                            "rows": [["imported", "1"]]
                        })
                    } else {
                        json!({ "columns": [], "rows": [] })
                    };
                    replies.push(Ok(Inbound::Part {
                        id,
                        body: raw(&page).expect("page"),
                    }));
                    replies.push(Ok(Inbound::Done {
                        id,
                        body: raw(&json!(null)).expect("done"),
                    }));
                }
                _ => {}
            }
        }
        if replies.is_empty() {
            break;
        }
        out = rt.turn(replies);
    }

    let wire = serde_json::to_vec(&[Inbound::Render {
        id: 99,
        surface: Surface::new(Point::IslandPage, PAGE_MAIN),
        frame: Frame {
            width: 180,
            height: 320,
            dark: true,
        },
    }])
    .expect("render req");
    let out = rt.turn(read_batch(&wire));
    let done = out
        .into_iter()
        .find_map(|msg| match msg {
            Outbound::Done { id: 99, body } => Some(body),
            _ => None,
        })
        .expect("render response");
    let node: Node = serde_json::from_str(done.get()).expect("valid node");
    check(&node).expect("narrow view passes view::check");
    let _ = CARGO_TOML;
    node
}

#[test]
fn narrow_180px_window_switches_table_to_3_columns_and_contracts_heatmap_to_18_weeks() {
    let cost_node = render_narrow("cost");
    let table = find_table(&cost_node, "cost-breakdown").expect("narrow cost table");
    let col_ids: Vec<&str> = table.columns.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(col_ids, ["name", "amount", "share"]);

    let tokens_node = render_narrow("tokens");
    let heat = find_chart(&tokens_node, ChartKind::Heat).expect("narrow heatmap");
    assert_eq!(heat.series[0].values.len(), 18 * 7);
}

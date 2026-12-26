mod support;

use std::{
    future::Future,
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use agent_cost::{
    budget::{BudgetPeriod, BudgetWatch, Budgets},
    day::{DAY_MS, HOUR_MS, periods},
    entries::{ClaudeState, CodexState, CostEntry, Tokens, claude_entry, codex_entry},
    prices::{
        Price, PriceTable, REFRESH_AFTER_MS, RETRY_AFTER_MS, SOURCE, built_in, download, lookup,
        needs_refresh, parse_table, parse_table_paced,
    },
    services::HttpV1,
    totals::{
        BreakdownPeriod, CostBreakdownItem, CostReport, CostTotals, active_block, breakdown,
        entry_cost, format_share, format_usd, normalize_model, normalize_project, overview_rows,
        ranked_rows, totals,
    },
};
use fuyu_plugin::api::Contract;
use fuyu_system_base::timer::{FakeTimer, Pace};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1, Validators};
use serde_json::json;

fn poll_ready<T>(fut: impl Future<Output = T>) -> T {
    match pin!(fut).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(val) => val,
        Poll::Pending => panic!("expected synchronous completion"),
    }
}

#[test]
fn claude_splits_5m_and_1h_cache_and_applies_fast_and_cost_override() {
    let mut state = ClaudeState::default();
    let cwd_line = json!({ "type": "user", "cwd": "E:/repo/app" }).to_string();
    assert!(claude_entry(&mut state, &cwd_line).is_none());
    assert_eq!(state.cwd.as_deref(), Some("E:/repo/app"));

    let fast_line = json!({
        "timestamp": "2027-01-15T06:00:00Z",
        "requestId": "req_1",
        "message": {
            "id": "msg_1",
            "model": "claude-opus-4-6",
            "usage": {
                "input_tokens": 1000,
                "output_tokens": 200,
                "cache_creation_input_tokens": 500,
                "cache_creation": { "ephemeral_1h_input_tokens": 300 },
                "cache_read_input_tokens": 400,
                "speed": "fast"
            }
        }
    })
    .to_string();

    let parsed = claude_entry(&mut state, &fast_line).expect("parsed claude entry");
    assert_eq!(parsed.cwd.as_deref(), Some("E:/repo/app"));
    assert_eq!(parsed.key.as_deref(), Some("msg_1:req_1"));
    assert!(parsed.fast);
    assert_eq!(
        parsed.tokens,
        Tokens {
            input: 1000,
            output: 200,
            cache_write: 200,
            cache_write_hour: 300,
            cache_read: 400,
        }
    );

    let price = Price {
        input: 0.001,
        output: 0.005,
        cache_write: Some(0.002),
        cache_write_hour: Some(0.004),
        cache_read: Some(0.0001),
        fast: Some(6.0),
    };
    let expected_base = 1000.0 * 0.001 + 200.0 * 0.005 + 200.0 * 0.002 + 300.0 * 0.004 + 400.0 * 0.0001;
    let cost = entry_cost(&parsed, Some(&price)).expect("cost");
    assert!((cost - expected_base * 6.0).abs() < 1e-9);

    let override_line = json!({
        "timestamp": "2027-01-15T06:05:00Z",
        "costUSD": 1.75,
        "message": {
            "id": "msg_2",
            "model": "unknown-private-model",
            "usage": { "input_tokens": 10, "output_tokens": 10 }
        }
    })
    .to_string();
    let overridden = claude_entry(&mut state, &override_line).expect("override entry");
    assert_eq!(entry_cost(&overridden, None), Some(1.75));
}

#[test]
fn codex_prefers_last_usage_dedups_identical_totals_and_splits_cached_input() {
    let mut state = CodexState::default();
    let meta = json!({
        "timestamp": "2027-01-15T01:00:00Z",
        "type": "session_meta",
        "payload": { "cwd": "/work/alpha" }
    })
    .to_string();
    assert!(codex_entry(&mut state, &meta).is_none());

    let fallback_line = support::codex_total_line("2027-01-15T01:01:00Z", 1000, 300, 100, 250);
    let first = codex_entry(&mut state, &fallback_line).expect("first codex");
    assert_eq!(first.model, "gpt-5");
    assert_eq!(first.cwd.as_deref(), Some("/work/alpha"));
    assert_eq!(
        first.tokens,
        Tokens {
            input: 600,
            output: 250,
            cache_write: 100,
            cache_write_hour: 0,
            cache_read: 300,
        }
    );

    assert!(codex_entry(&mut state, &fallback_line).is_none());

    let turn = support::codex_turn("2027-01-15T01:02:00Z", "gpt-5-codex", "/work/beta");
    assert!(codex_entry(&mut state, &turn).is_none());

    let second_total = support::codex_total_line("2027-01-15T01:03:00Z", 1500, 400, 150, 350);
    let second = codex_entry(&mut state, &second_total).expect("delta codex");
    assert_eq!(second.model, "gpt-5-codex");
    assert_eq!(second.cwd.as_deref(), Some("/work/beta"));
    assert_eq!(
        second.tokens,
        Tokens {
            input: 350,
            output: 100,
            cache_write: 50,
            cache_write_hour: 0,
            cache_read: 100,
        }
    );

    let both = json!({
        "timestamp": "2027-01-15T01:04:00Z",
        "type": "event_msg",
        "payload": {
            "type": "token_count",
            "info": {
                "model": "o3-mini",
                "last_token_usage": {
                    "input_tokens": 200,
                    "cached_input_tokens": 50,
                    "output_tokens": 80
                },
                "total_token_usage": {
                    "input_tokens": 99999,
                    "cached_input_tokens": 0,
                    "output_tokens": 99999
                }
            }
        }
    })
    .to_string();
    let third = codex_entry(&mut state, &both).expect("last_token_usage wins");
    assert_eq!(third.model, "o3-mini");
    assert_eq!(third.tokens.input, 150);
    assert_eq!(third.tokens.cache_read, 50);
    assert_eq!(third.tokens.output, 80);
}

#[test]
fn model_lookup_handles_prefixes_brackets_dates_and_longest_prefix() {
    let table = built_in();
    assert!(!table.is_empty());

    let exact = lookup(&table, "claude-sonnet-4-5").expect("sonnet");
    assert_eq!(
        lookup(&table, "anthropic/Claude-Sonnet-4-5[1m]"),
        Some(exact)
    );
    assert_eq!(
        lookup(&table, "claude-sonnet-4-5-20250929"),
        Some(exact)
    );
    assert_eq!(
        lookup(&table, "claude-sonnet-4-5@20250929"),
        Some(exact)
    );

    let mut custom = PriceTable::new();
    let base_gpt = Price {
        input: 1.0,
        output: 2.0,
        ..Price::default()
    };
    let codex_gpt = Price {
        input: 3.0,
        output: 4.0,
        ..Price::default()
    };
    custom.insert("gpt-5".to_owned(), base_gpt);
    custom.insert("gpt-5-codex".to_owned(), codex_gpt.clone());
    assert_eq!(lookup(&custom, "gpt-5-codex-preview"), Some(&codex_gpt));
    assert!(lookup(&custom, "mystery-llm-1").is_none());
}

#[test]
fn litellm_parser_filters_models_and_download_respects_status_and_pace() {
    let sample = json!({
        "sample_spec": { "input_cost_per_token": "not-a-number" },
        "claude-sonnet-4-6": { "input_cost_per_token": 0.000003, "output_cost_per_token": 0.000015 },
        "gpt-5.2": { "input_cost_per_token": 0.000002, "output_cost_per_token": 0.000008 },
        "codex-mini-latest": { "input_cost_per_token": 0.0000015, "output_cost_per_token": 0.000006 },
        "o4-mini": { "input_cost_per_token": 0.0000011, "output_cost_per_token": 0.0000044 },
        "openrouter/claude-sonnet-4-6": { "input_cost_per_token": 0.000003, "output_cost_per_token": 0.000015 },
        "gemini-2.5-pro": { "input_cost_per_token": 0.000001, "output_cost_per_token": 0.000004 },
        "oracle-model": { "input_cost_per_token": 0.000001, "output_cost_per_token": 0.000004 },
        "gpt-negative": { "input_cost_per_token": -1.0, "output_cost_per_token": 0.001 }
    })
    .to_string();

    let parsed = parse_table(&sample).expect("valid price table");
    let keys: Vec<&str> = parsed.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        ["claude-sonnet-4-6", "codex-mini-latest", "gpt-5.2", "o4-mini"]
    );

    let timer = Arc::new(FakeTimer::default());
    let mut pace = Pace::new(Arc::clone(&timer) as Arc<_>);
    let paced = poll_ready(parse_table_paced(&sample, &mut pace)).expect("paced table");
    assert_eq!(paced, parsed);

    let net = Arc::new(FakeNet::default());
    net.answer(vec![
        Chunk::Head {
            status: 200,
            url: SOURCE.to_owned(),
            headers: Vec::new(),
            not_modified: false,
            validators: Validators::default(),
        },
        Chunk::Text { text: sample },
        Chunk::End { bytes: 128 },
    ]);
    let downloaded = poll_ready(download(
        HttpV1::proxy(NetV1::serve(Arc::clone(&net) as Arc<_>)),
        Arc::clone(&timer) as Arc<_>,
    ))
    .expect("downloaded");
    assert_eq!(downloaded.len(), 4);

    net.answer(vec![Chunk::Head {
        status: 503,
        url: SOURCE.to_owned(),
        headers: Vec::new(),
        not_modified: false,
        validators: Validators::default(),
    }]);
    let err = poll_ready(download(
        HttpV1::proxy(NetV1::serve(net as Arc<_>)),
        timer as Arc<_>,
    ))
    .expect_err("503 fails");
    assert_eq!(err.code, "http");

    assert!(needs_refresh(None, None, 1_000_000));
    assert!(!needs_refresh(Some(1_000_000), None, 1_000_000 + REFRESH_AFTER_MS - 1));
    assert!(needs_refresh(Some(1_000_000), None, 1_000_000 + REFRESH_AFTER_MS));
    assert!(!needs_refresh(None, Some(1_000_000), 1_000_000 + RETRY_AFTER_MS - 1));
    assert!(needs_refresh(None, Some(1_000_000), 1_000_000 + RETRY_AFTER_MS));
}

#[test]
fn windows_5h_block_day_monday_week_and_unpriced_models_follow_rules() {
    let now_ms = 1_800_000_000_000_i64;
    let p = periods(now_ms, 480);
    assert!(p.week_start < p.day_start);
    assert_eq!((p.day_start - p.week_start) / DAY_MS, 4);

    let t1 = now_ms - 2 * HOUR_MS + 15 * 60_000;
    let t2 = now_ms - 30 * 60_000;
    let block = active_block(&[t1, t2], now_ms).expect("active 5h block");
    assert_eq!(block.0, (t1 / HOUR_MS) * HOUR_MS);
    assert_eq!(block.1 - block.0, 5 * HOUR_MS);
    assert!(active_block(&[now_ms - 6 * HOUR_MS], now_ms).is_none());

    let mut table = PriceTable::new();
    table.insert(
        "claude-sonnet-4-5".to_owned(),
        Price {
            input: 0.01,
            output: 0.02,
            ..Price::default()
        },
    );

    let week_only = CostEntry {
        at_ms: p.week_start + HOUR_MS,
        model: "claude-sonnet-4-5".to_owned(),
        cwd: Some("E:\\Work\\Fuyu".to_owned()),
        tokens: Tokens {
            input: 100,
            output: 50,
            ..Tokens::default()
        },
        key: Some("m1:r1".to_owned()),
        ..CostEntry::default()
    };
    let today_morning = CostEntry {
        at_ms: p.day_start + HOUR_MS,
        model: "claude-sonnet-4-5".to_owned(),
        cwd: Some("e:/Work/Fuyu/.claude/worktrees/fix-bug".to_owned()),
        tokens: Tokens {
            input: 200,
            output: 50,
            ..Tokens::default()
        },
        key: Some("m2:r2".to_owned()),
        ..CostEntry::default()
    };
    let in_block = CostEntry {
        at_ms: now_ms - 20 * 60_000,
        model: "claude-sonnet-4-5".to_owned(),
        cwd: Some("E:/Work/Fuyu-lane-3".to_owned()),
        tokens: Tokens {
            input: 100,
            output: 100,
            ..Tokens::default()
        },
        key: Some("m3:r3".to_owned()),
        ..CostEntry::default()
    };
    let duplicate_in_block = in_block.clone();
    let unpriced_real = CostEntry {
        at_ms: now_ms - 10 * 60_000,
        model: "custom-model-v9".to_owned(),
        tokens: Tokens {
            input: 500,
            output: 500,
            ..Tokens::default()
        },
        ..CostEntry::default()
    };
    let synthetic = CostEntry {
        at_ms: now_ms - 5 * 60_000,
        model: "<synthetic>".to_owned(),
        tokens: Tokens {
            input: 500,
            output: 500,
            ..Tokens::default()
        },
        ..CostEntry::default()
    };

    let entries = [
        &week_only,
        &today_morning,
        &in_block,
        &duplicate_in_block,
        &unpriced_real,
        &synthetic,
    ];
    let sum = totals(&entries, &table, p);
    assert_eq!(sum.five_hour, 3.0);
    assert_eq!(sum.today, 6.0);
    assert_eq!(sum.week, 8.0);
    assert_eq!(sum.unpriced, vec!["custom-model-v9".to_owned()]);

    let split = breakdown(&entries, &[], &table, p);
    assert_eq!(split.by_project.len(), 1);
    assert_eq!(split.by_project[0].label, "Fuyu");
    assert_eq!(split.by_project[0].today, 6.0);
    assert_eq!(split.by_project[0].week, 8.0);
}

#[test]
fn project_and_model_normalization_ranking_and_budget_watch_work() {
    assert_eq!(
        normalize_project(Some("C:\\Work\\MyApp\\")).0,
        "c:/work/myapp"
    );
    assert_eq!(
        normalize_project(Some("/Users/me/fuyu/.claude/worktrees/feat-a")),
        (
            "/Users/me/fuyu".to_owned(),
            "fuyu".to_owned(),
            Some("/Users/me/fuyu".to_owned())
        )
    );
    assert_eq!(
        normalize_project(Some("D:/dev/fuyu-lanes/4")),
        (
            "d:/dev/fuyu".to_owned(),
            "fuyu".to_owned(),
            Some("D:/dev/fuyu".to_owned())
        )
    );
    assert_eq!(
        normalize_project(Some("D:/dev/fuyu-lane-12")),
        (
            "d:/dev/fuyu".to_owned(),
            "fuyu".to_owned(),
            Some("D:/dev/fuyu".to_owned())
        )
    );
    assert_eq!(
        normalize_project(None),
        (String::new(), String::new(), None)
    );
    assert_eq!(
        normalize_model("anthropic/Claude-Opus-4-6-20260201[1m]"),
        "claude-opus-4-6"
    );

    let items: Vec<CostBreakdownItem> = (1..=10)
        .map(|i| CostBreakdownItem {
            key: format!("p{i}"),
            label: format!("Proj {i}"),
            path: None,
            today: f64::from(i),
            week: f64::from(i) * 2.0,
        })
        .collect();
    let ranked = ranked_rows(
        &items,
        BreakdownPeriod::Day,
        "无项目",
        |n| format!("其余 {n} 项"),
        8,
    );
    assert_eq!(ranked.rows.len(), 9);
    assert_eq!(ranked.rows[0].label, "Proj 10");
    assert!(ranked.rows[8].is_other);
    assert_eq!(ranked.rows[8].other_count, 2);
    assert_eq!(ranked.rows[8].label, "其余 2 项");
    assert_eq!(ranked.rows[8].amount, 3.0);

    assert_eq!(format_usd(0.0), "$0.00");
    assert_eq!(format_usd(9.456), "$9.46");
    assert_eq!(format_usd(128.4), "$128");
    assert_eq!(format_share(0.0), "0%");
    assert_eq!(format_share(0.004), "<1%");
    assert_eq!(format_share(0.256), "26%");

    let mut report = CostReport {
        claude: CostTotals {
            today: 6.0,
            week: 20.0,
            ..CostTotals::default()
        },
        codex: CostTotals {
            today: 5.0,
            week: 35.0,
            ..CostTotals::default()
        },
        day_start: 1000,
        week_start: 500,
        ..CostReport::default()
    };
    let overview = overview_rows(&report, BreakdownPeriod::Day, "Claude Code", "Codex");
    assert_eq!(overview.rows.len(), 2);
    assert_eq!(overview.rows[0].label, "Claude Code");

    let mut watch = BudgetWatch::default();
    let budgets = Budgets::sanitize(10.0, 50.0);
    let first = watch.take(&report, budgets);
    assert_eq!(first.len(), 2);
    assert_eq!(first[0].period, BudgetPeriod::Day);
    assert_eq!(first[1].period, BudgetPeriod::Week);
    assert!(watch.take(&report, budgets).is_empty());

    watch.handed_back();
    assert_eq!(watch.take(&report, budgets).len(), 2);
    watch.acknowledged();
    assert!(watch.take(&report, budgets).is_empty());

    report.day_start = 2000;
    assert_eq!(watch.take(&report, budgets).len(), 1);
    assert_eq!(
        watch.take(&report, Budgets::sanitize(10.5, 50.0)).len(),
        1
    );
}

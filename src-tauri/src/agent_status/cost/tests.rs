use super::breakdown::{breakdown, normalize_model, normalize_project};
use super::entries::{claude_entry, codex_entry, ClaudeState, CodexState, Entry, Tokens, CODEX_FALLBACK_MODEL};
use super::ledger::{Kind, Ledger};
use super::prices::{built_in, lookup, needs_refresh, parse_table, Price};
use super::totals::{active_block, entry_cost, totals, Periods, BLOCK_MS};

const HOUR: i64 = 60 * 60 * 1000;

fn claude_line(id: &str, request: &str, at: &str, written: u64, hour: u64) -> String {
    format!(
        r#"{{"type":"assistant","timestamp":"{at}","requestId":"{request}","message":{{"id":"{id}","model":"claude-opus-5-5","content":[{{"type":"text","text":"hi"}}],"usage":{{"input_tokens":2,"cache_creation_input_tokens":{written},"cache_read_input_tokens":1000,"output_tokens":300,"speed":"standard","cache_creation":{{"ephemeral_1h_input_tokens":{hour},"ephemeral_5m_input_tokens":{}}}}}}}}}"#,
        written - hour
    )
}

fn price(input: f64, output: f64, write: f64, hour: f64, read: f64) -> Price {
    Price { input, output, cache_write: Some(write), cache_write_hour: Some(hour), cache_read: Some(read), multipliers: None }
}

fn entry(at_ms: i64, model: &str, key: Option<&str>, input: u64) -> Entry {
    Entry { at_ms, model: model.into(), cwd: None, tokens: Tokens { input, ..Tokens::default() }, fast: false, cost_usd: None, key: key.map(str::to_string) }
}

fn entry_in(at_ms: i64, model: &str, cwd: Option<&str>, key: Option<&str>, input: u64) -> Entry {
    Entry { at_ms, model: model.into(), cwd: cwd.map(str::to_string), tokens: Tokens { input, ..Tokens::default() }, fast: false, cost_usd: None, key: key.map(str::to_string) }
}

#[test]
fn claude_lines_split_the_hour_cache_from_the_five_minute_cache() {
    let mut state = ClaudeState::default();
    let entry = claude_entry(&mut state, &claude_line("msg_1", "req_1", "2026-11-30T10:00:00.000Z", 29_635, 20_000)).expect("entry");
    assert_eq!(entry.model, "claude-opus-5-5");
    assert_eq!(entry.tokens, Tokens { input: 2, output: 300, cache_write: 9_635, cache_write_hour: 20_000, cache_read: 1_000 });
    assert_eq!(entry.key.as_deref(), Some("msg_1:req_1"));
    assert!(!entry.fast);
    assert!(claude_entry(&mut state, r#"{"type":"user","timestamp":"2026-11-30T10:00:00Z","message":{"role":"user","content":"usage"}}"#).is_none());
    assert!(claude_entry(&mut state, "not json \"usage\" \"output_tokens\"").is_none());
}

#[test]
fn claude_cost_prices_each_token_kind_like_ccusage() {
    let mut state = ClaudeState::default();
    let entry = claude_entry(&mut state, &claude_line("m", "r", "2026-11-30T10:00:00Z", 1_000_000, 400_000)).expect("entry");
    let opus = price(4e-6, 2e-5, 5e-6, 8e-6, 2e-7);
    let cost = entry_cost(&entry, Some(&opus)).expect("priced");
    let expected = 2.0 * 4e-6 + 300.0 * 2e-5 + 600_000.0 * 5e-6 + 400_000.0 * 8e-6 + 1_000.0 * 2e-7;
    assert!((cost - expected).abs() < 1e-9);
    let fast = Entry { fast: true, ..entry.clone() };
    let doubled = Price { multipliers: serde_json::from_str(r#"{"fast":2}"#).ok(), ..opus.clone() };
    assert!((entry_cost(&fast, Some(&doubled)).expect("priced") - expected * 2.0).abs() < 1e-9);
    let logged = Entry { cost_usd: Some(1.5), ..entry };
    assert_eq!(entry_cost(&logged, None), Some(1.5));
}

#[test]
fn codex_counts_each_turn_once_with_cached_input_at_the_read_price() {
    let mut state = CodexState::default();
    let context = r#"{"timestamp":"2026-11-22T19:40:26Z","type":"turn_context","payload":{"model":"gpt-5.6-terra","cwd":"/x"}}"#;
    assert!(codex_entry(&mut state, context).is_none());
    let count = |at: &str, total: (u64, u64, u64), last: (u64, u64, u64)| {
        format!(
            r#"{{"timestamp":"{at}","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{},"cached_input_tokens":{},"output_tokens":{}}},"last_token_usage":{{"input_tokens":{},"cached_input_tokens":{},"output_tokens":{}}}}}}}}}"#,
            total.0, total.1, total.2, last.0, last.1, last.2
        )
    };
    let first = codex_entry(&mut state, &count("2026-11-22T19:42:14Z", (28_245, 0, 194), (28_245, 0, 194))).expect("first");
    assert_eq!(first.model, "gpt-5.6-terra");
    assert_eq!(first.tokens, Tokens { input: 28_245, output: 194, ..Tokens::default() });
    let repeated = count("2026-11-22T19:42:15Z", (28_245, 0, 194), (28_245, 0, 194));
    assert!(codex_entry(&mut state, &repeated).is_none());
    let second = codex_entry(&mut state, &count("2026-11-22T19:42:24Z", (58_214, 27_392, 342), (29_969, 27_392, 148))).expect("second");
    assert_eq!(second.tokens, Tokens { input: 2_577, output: 148, cache_read: 27_392, ..Tokens::default() });
    let written = r#"{"timestamp":"2026-11-22T19:43:00Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":1000,"cached_input_tokens":600,"cache_write_input_tokens":300,"output_tokens":5}}}}"#;
    let third = codex_entry(&mut state, written).expect("third");
    assert_eq!(third.tokens, Tokens { input: 100, output: 5, cache_write: 300, cache_read: 600, ..Tokens::default() });
    let mut fresh = CodexState::default();
    let only_total = r#"{"timestamp":"2026-11-22T19:42:24Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":10,"cached_input_tokens":4,"output_tokens":3}}}}"#;
    let guessed = codex_entry(&mut fresh, only_total).expect("from totals");
    assert_eq!(guessed.model, CODEX_FALLBACK_MODEL);
    assert_eq!(guessed.tokens, Tokens { input: 6, output: 3, cache_read: 4, ..Tokens::default() });
}

#[test]
fn blocks_start_on_the_hour_and_end_after_five_hours_or_a_gap() {
    let base = 1_795_000_000_000 - 1_795_000_000_000 % HOUR;
    let times = [base + 10 * 60_000, base + HOUR, base + 2 * HOUR];
    assert_eq!(active_block(&times, base + 3 * HOUR), Some((base, base + BLOCK_MS)));
    assert_eq!(active_block(&times, base + BLOCK_MS), None);
    let gap = [base, base + 6 * HOUR + 30 * 60_000];
    assert_eq!(active_block(&gap, base + 7 * HOUR), Some((base + 6 * HOUR, base + 11 * HOUR)));
    let long = [base, base + 4 * HOUR, base + 5 * HOUR + 1];
    assert_eq!(active_block(&long, base + 5 * HOUR + 2), Some((base + 5 * HOUR, base + 10 * HOUR)));
    assert_eq!(active_block(&[], base), None);
}

#[test]
fn totals_skip_duplicate_messages_and_split_block_day_and_week() {
    let base = 1_795_000_000_000 - 1_795_000_000_000 % HOUR;
    let table = [("claude-opus-5-5".to_string(), price(1.0, 0.0, 0.0, 0.0, 0.0))].into_iter().collect();
    let periods = Periods { now_ms: base + 29 * HOUR + 30 * 60_000, day_start: base + 24 * HOUR, week_start: base };
    let entries = [
        entry(base + HOUR, "claude-opus-5-5", Some("a"), 1),
        entry(base + 25 * HOUR, "claude-opus-5-5", Some("b"), 2),
        entry(base + 25 * HOUR, "claude-opus-5-5", Some("b"), 2),
        entry(base + 29 * HOUR, "claude-opus-5-5", None, 4),
        entry(base + 29 * HOUR, "made-up-model", None, 8),
        entry(base + 29 * HOUR, "<synthetic>", None, 0),
    ];
    let refs: Vec<&Entry> = entries.iter().collect();
    let result = totals(&refs, &table, periods);
    assert_eq!(result.week, 7.0);
    assert_eq!(result.today, 6.0);
    assert_eq!(result.five_hour, 6.0);
    assert_eq!(result.block_start, Some(base + 25 * HOUR));
    assert_eq!(result.unpriced, vec!["made-up-model".to_string()]);
}

#[test]
fn model_names_fall_back_to_dated_and_prefixed_forms() {
    let table = built_in();
    assert!(table.len() > 50);
    for model in ["claude-opus-5-5", "claude-fable-5-2", "claude-haiku-5-5", "gpt-5.6-terra", "gpt-5-codex"] {
        assert!(lookup(&table, model).is_some(), "{model}");
    }
    assert_eq!(lookup(&table, "anthropic/claude-opus-5-5"), lookup(&table, "claude-opus-5-5"));
    assert_eq!(lookup(&table, "claude-opus-5-5-20261101"), lookup(&table, "claude-opus-5-5"));
    assert_eq!(lookup(&table, "claude-opus-5-5[1m]"), lookup(&table, "claude-opus-5-5"));
    assert_eq!(lookup(&table, "gpt-5.6-terra-preview"), lookup(&table, "gpt-5.6-terra"));
    assert!(lookup(&table, "llama-3").is_none());
}

#[test]
fn downloaded_tables_keep_only_claude_and_gpt_chat_prices() {
    let text = r#"{"sample_spec":{"input_cost_per_token":"x"},
        "claude-new":{"input_cost_per_token":1e-6,"output_cost_per_token":2e-6,"cache_read_input_token_cost":1e-7,"litellm_provider":"anthropic"},
        "bedrock/claude-new":{"input_cost_per_token":9},
        "gemini-pro":{"input_cost_per_token":1e-6,"output_cost_per_token":2e-6},
        "o3":{"input_cost_per_token":2e-6,"output_cost_per_token":8e-6}}"#;
    let table = parse_table(text).expect("table");
    assert_eq!(table.keys().collect::<Vec<_>>(), vec!["claude-new", "o3"]);
    assert_eq!(table["claude-new"].cache_read, Some(1e-7));
    assert!(parse_table("{}").is_none());
    assert!(parse_table("<html>").is_none());
}

#[test]
fn prices_refresh_once_a_day_and_retry_hourly() {
    let now = 1_795_000_000_000;
    assert!(needs_refresh(None, None, now));
    assert!(!needs_refresh(Some(now - HOUR), None, now));
    assert!(needs_refresh(Some(now - 25 * HOUR), None, now));
    assert!(!needs_refresh(None, Some(now - 10 * 60_000), now));
    assert!(needs_refresh(None, Some(now - 2 * HOUR), now));
}

#[test]
fn periods_start_at_local_midnight_and_monday() {
    let periods = super::periods(1_795_000_000_000).expect("periods");
    assert!(periods.day_start <= periods.now_ms && periods.now_ms - periods.day_start < 25 * HOUR);
    assert!(periods.week_start <= periods.day_start && periods.day_start - periods.week_start < 7 * 25 * HOUR);
}

#[test]
fn claude_and_codex_entries_capture_cwd_from_header_or_turn_lines() {
    let mut claude_state = ClaudeState::default();
    assert!(claude_entry(&mut claude_state, r#"{"type":"user","cwd":"E:\\Projects\\fuyu","timestamp":"2026-11-30T10:00:00Z"}"#).is_none());
    let from_state = claude_entry(&mut claude_state, &claude_line("m1", "r1", "2026-11-30T10:01:00Z", 10, 0)).expect("entry");
    assert_eq!(from_state.cwd.as_deref(), Some(r"E:\Projects\fuyu"));

    let mut codex_state = CodexState::default();
    assert!(codex_entry(&mut codex_state, r#"{"timestamp":"2026-11-30T10:00:00Z","type":"session_meta","payload":{"cwd":"/Users/me/fuyu"}}"#).is_none());
    let token_line = r#"{"timestamp":"2026-11-30T10:01:00Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":100,"cached_input_tokens":0,"output_tokens":20}}}}"#;
    let first = codex_entry(&mut codex_state, token_line).expect("first");
    assert_eq!(first.cwd.as_deref(), Some("/Users/me/fuyu"));
    assert!(codex_entry(&mut codex_state, r#"{"timestamp":"2026-11-30T10:02:00Z","type":"turn_context","payload":{"model":"gpt-5.6-terra","cwd":"/Users/me/other"}}"#).is_none());
    let second = codex_entry(&mut codex_state, token_line).expect("second");
    assert_eq!(second.cwd.as_deref(), Some("/Users/me/other"));
}

#[test]
fn project_and_model_normalization_merges_worktrees_slashes_and_dated_models() {
    assert_eq!(
        normalize_project(Some(r"E:\Projects\fuyu\")),
        ("e:/projects/fuyu".into(), "fuyu".into(), Some("E:/Projects/fuyu".into()))
    );
    assert_eq!(
        normalize_project(Some(r"e:/projects/fuyu/.claude/worktrees/feat-1")),
        ("e:/projects/fuyu".into(), "fuyu".into(), Some("e:/projects/fuyu".into()))
    );
    assert_eq!(
        normalize_project(Some("/Users/me/fuyu-lane-3")),
        ("/Users/me/fuyu".into(), "fuyu".into(), Some("/Users/me/fuyu".into()))
    );
    assert_eq!(
        normalize_project(Some("/Users/me/fuyu-lanes/2")),
        ("/Users/me/fuyu".into(), "fuyu".into(), Some("/Users/me/fuyu".into()))
    );
    assert_eq!(normalize_project(None), (String::new(), String::new(), None));
    assert_eq!(normalize_model("anthropic/claude-opus-5-5-20261101[1m]"), "claude-opus-5-5");
    assert_eq!(normalize_model("  GPT-5.6-terra "), "gpt-5.6-terra");
}

#[test]
fn breakdown_aggregates_projects_and_models_across_claude_and_codex() {
    let base = 1_795_000_000_000 - 1_795_000_000_000 % HOUR;
    let table = [
        ("claude-opus-5-5".to_string(), price(1.0, 0.0, 0.0, 0.0, 0.0)),
        ("claude-haiku-5-5".to_string(), price(0.5, 0.0, 0.0, 0.0, 0.0)),
        ("gpt-5.6-terra".to_string(), price(2.0, 0.0, 0.0, 0.0, 0.0)),
    ]
    .into_iter()
    .collect();
    let periods = Periods { now_ms: base + 30 * HOUR, day_start: base + 24 * HOUR, week_start: base };
    let claude = [
        entry_in(base + HOUR, "anthropic/claude-opus-5-5-20261101[1m]", Some(r"E:\Projects\fuyu"), Some("k1"), 3),
        entry_in(base + HOUR, "claude-opus-5-5", Some(r"E:\Projects\fuyu"), Some("k1"), 3),
        entry_in(base + 25 * HOUR, "claude-opus-5-5", Some(r"e:/projects/fuyu/.claude/worktrees/w1"), Some("k2"), 4),
        entry_in(base + 26 * HOUR, "claude-haiku-5-5", Some(r"E:\Projects\docs"), None, 6),
        entry_in(base + 26 * HOUR, "unpriced-model", Some(r"E:\Projects\docs"), None, 99),
        entry_in(base - HOUR, "claude-opus-5-5", Some(r"E:\Projects\ancient"), None, 50),
    ];
    let codex = [
        entry_in(base + 27 * HOUR, "gpt-5.6-terra", Some(r"E:\Projects\fuyu"), None, 2),
        entry_in(base + 28 * HOUR, "gpt-5.6-terra", None, None, 1),
    ];
    let c_refs: Vec<&Entry> = claude.iter().collect();
    let x_refs: Vec<&Entry> = codex.iter().collect();
    let result = breakdown(&c_refs, &x_refs, &table, periods);

    assert_eq!(result.by_project.len(), 3);
    assert_eq!(result.by_project[0].label, "fuyu");
    assert_eq!(result.by_project[0].today, 8.0);
    assert_eq!(result.by_project[0].week, 11.0);
    assert_eq!(result.by_project[1].label, "docs");
    assert_eq!(result.by_project[1].today, 3.0);
    assert_eq!(result.by_project[1].week, 3.0);
    assert_eq!(result.by_project[2].key, "");
    assert_eq!(result.by_project[2].today, 2.0);
    assert_eq!(result.by_project[2].week, 2.0);

    assert_eq!(result.by_model.len(), 3);
    assert_eq!(result.by_model[0].label, "claude-opus-5-5");
    assert_eq!(result.by_model[0].today, 4.0);
    assert_eq!(result.by_model[0].week, 7.0);
    assert_eq!(result.by_model[1].label, "gpt-5.6-terra");
    assert_eq!(result.by_model[1].today, 6.0);
    assert_eq!(result.by_model[1].week, 6.0);
    assert_eq!(result.by_model[2].label, "claude-haiku-5-5");
    assert_eq!(result.by_model[2].today, 3.0);
    assert_eq!(result.by_model[2].week, 3.0);
}

#[test]
fn ledger_feeds_project_and_model_breakdown_from_jsonl_files() {
    let dir = std::env::temp_dir().join(format!("fuyu-cost-breakdown-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    let claude_path = dir.join("claude.jsonl");
    let codex_path = dir.join("codex.jsonl");
    std::fs::write(
        &claude_path,
        concat!(
            "{\"type\":\"user\",\"cwd\":\"/work/alpha\",\"timestamp\":\"2026-11-30T09:00:00Z\"}\n",
            "{\"type\":\"assistant\",\"timestamp\":\"2026-11-30T10:00:00Z\",\"requestId\":\"r1\",\"message\":{\"id\":\"m1\",\"model\":\"claude-opus-5-5\",\"usage\":{\"input_tokens\":1000,\"output_tokens\":0}}}\n"
        ),
    )
    .expect("write claude");
    std::fs::write(
        &codex_path,
        concat!(
            "{\"timestamp\":\"2026-11-30T09:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/work/alpha\"}}\n",
            "{\"timestamp\":\"2026-11-30T09:05:00Z\",\"type\":\"turn_context\",\"payload\":{\"model\":\"gpt-5.6-terra\"}}\n",
            "{\"timestamp\":\"2026-11-30T10:05:00Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"last_token_usage\":{\"input_tokens\":500,\"cached_input_tokens\":0,\"output_tokens\":0}}}}\n"
        ),
    )
    .expect("write codex");

    let mut ledger = Ledger::default();
    let files = vec![(claude_path.clone(), Kind::Claude), (codex_path.clone(), Kind::Codex)];
    let day_start = crate::agent_status::parse_timestamp_ms("2026-11-30T00:00:00Z").expect("day");
    ledger.update(&files, day_start - HOUR);
    let table = [
        ("claude-opus-5-5".to_string(), price(0.001, 0.0, 0.0, 0.0, 0.0)),
        ("gpt-5.6-terra".to_string(), price(0.002, 0.0, 0.0, 0.0, 0.0)),
    ]
    .into_iter()
    .collect();
    let periods = Periods { now_ms: day_start + 12 * HOUR, day_start, week_start: day_start };
    let result = breakdown(&ledger.entries(Kind::Claude, &files), &ledger.entries(Kind::Codex, &files), &table, periods);
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(result.by_project.len(), 1);
    assert_eq!(result.by_project[0].label, "alpha");
    assert_eq!(result.by_project[0].today, 2.0);
    assert_eq!(result.by_project[0].week, 2.0);
    assert_eq!(result.by_model.len(), 2);
}

#[test]
#[ignore = "reads this computer's Claude Code and Codex logs to compare with ccusage"]
fn prints_this_computers_daily_costs() {
    use super::ledger::{Kind, Ledger};
    let home = std::path::PathBuf::from(std::env::var("HOME").expect("home"));
    let now = chrono::Utc::now().timestamp_millis();
    let days: i64 = std::env::var("COST_PROBE_DAYS").ok().and_then(|days| days.parse().ok()).unwrap_or(8);
    let since = now - (days + 1) * 24 * HOUR;
    let files = super::listed_files(&home, since);
    let mut ledger = Ledger::default();
    let started = std::time::Instant::now();
    ledger.update(&files, since);
    println!("read {} files in {:?}", files.len(), started.elapsed());
    let table = built_in();
    for kind in [Kind::Claude, Kind::Codex] {
        let entries = ledger.entries(kind, &files);
        for back in (0..days).rev() {
            let Some(day) = super::periods(now - back * 24 * HOUR) else { continue };
            let end = day.day_start + 24 * HOUR;
            let within: Vec<&Entry> = entries.iter().copied().filter(|entry| entry.at_ms < end).collect();
            let result = totals(&within, &table, Periods { now_ms: end - 1, day_start: day.day_start, week_start: day.day_start });
            let date = chrono::DateTime::from_timestamp_millis(day.day_start + 12 * HOUR).map(|at| at.with_timezone(&chrono::Local).date_naive());
            println!("{kind:?} {date:?} today={:.2} unpriced={:?}", result.today, result.unpriced);
        }
        let current = super::periods(now).expect("periods");
        let result = totals(&entries, &table, current);
        println!("{kind:?} now block={:?}..{:?} five_hour={:.2} today={:.2} week={:.2}", result.block_start, result.block_end, result.five_hour, result.today, result.week);
    }
    let started = std::time::Instant::now();
    ledger.update(&files, since);
    println!("second read in {:?}", started.elapsed());
}

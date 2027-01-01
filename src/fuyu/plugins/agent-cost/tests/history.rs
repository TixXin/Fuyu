mod support;

use std::{
    future::Future,
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use agent_cost::{
    day::{from_civil, local_date_key, parse_timestamp_ms, shift_date, to_civil},
    entries::AgentSource,
    history::{
        DayTokens, MAX_HEATMAP_WEEKS, MIN_HEATMAP_WEEKS, TokenCounts, TokenHistoryDay, TokenRange,
        build_heatmap_grid, compute_overview, compute_share, format_compact_tokens,
        visible_heatmap_weeks,
    },
    index::{Index, TrackedFile},
    prices::built_in,
    scan::{MAX_LINE_BYTES, ScanOptions, ScanOutcome, run_scan},
    services::{DiskV1, RunnerV1, StoreDb, StoreDbV1, TreeScanV1},
    store::{open, persist},
};
use fuyu_plugin::api::Contract;
use fuyu_system_base::timer::{FakeTimer, Timer};
use fuyu_system_data::{db::DbV1, fs::FsV1, scan::ScanV1};
use fuyu_system_machine::process::ProcessV1;
use serde_json::json;

use crate::support::{HOME_DIR, NOW_MS, TODAY_KEY, World, claude_line, codex_last_line, codex_total_line, codex_turn};

fn poll_ready<T>(fut: impl Future<Output = T>) -> T {
    match pin!(fut).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(val) => val,
        Poll::Pending => panic!("expected synchronous completion"),
    }
}

fn scan_world(world: &World, timer: Arc<dyn Timer>, index: Index, options: ScanOptions) -> ScanOutcome {
    let fs = DiskV1::proxy(FsV1::serve(Arc::clone(&world.fs) as Arc<_>));
    let scan = TreeScanV1::proxy(ScanV1::serve(Arc::clone(&world.scan) as Arc<_>));
    let proc = RunnerV1::proxy(ProcessV1::serve(Arc::clone(&world.process) as Arc<_>));
    poll_ready(run_scan(fs, scan, proc, timer, index, options))
}

fn db_proxy(world: &World) -> Arc<dyn StoreDb> {
    StoreDbV1::proxy(DbV1::serve(Arc::clone(&world.db) as Arc<_>))
}

fn default_options() -> ScanOptions {
    ScanOptions {
        claude_on: true,
        codex_on: true,
        claude_dir: String::new(),
        codex_dir: String::new(),
        now_ms: NOW_MS as i64,
        offset_min: 480,
    }
}

#[test]
fn civil_calendar_and_local_midnight_splitting_handle_leap_years_and_timezones() {
    for date in ["1970-01-01", "2000-02-29", "2024-02-29", "2027-01-15", "2100-02-28"] {
        let parts = agent_cost::day::parse_date_parts(date).expect("valid date");
        let num = from_civil(parts.0, parts.1, parts.2);
        let back = to_civil(num);
        assert_eq!(back, parts);
    }
    assert!(agent_cost::day::parse_date_parts("2027-02-29").is_none());

    let before_bj_midnight = parse_timestamp_ms("2027-01-14T15:59:59Z").expect("ts1");
    let at_bj_midnight = parse_timestamp_ms("2027-01-14T16:00:00Z").expect("ts2");
    assert_eq!(local_date_key(before_bj_midnight, 480), "2027-01-14");
    assert_eq!(local_date_key(at_bj_midnight, 480), "2027-01-15");
    assert_eq!(local_date_key(at_bj_midnight, -300), "2027-01-14");
}

#[test]
fn incremental_scan_skips_unchanged_reads_only_appended_bytes_resets_truncated_and_persists() {
    let world = World::new();
    let claude_path = format!("{HOME_DIR}/.claude/projects/demo/session.jsonl");
    let codex_path = format!(
        "{HOME_DIR}/.codex/sessions/2027/01/15/rollout-2027-01-15-11111111-2222-3333-4444-555555555555.jsonl"
    );

    let line1 = format!(
        "{}\n",
        claude_line(
            "2027-01-15T01:00:00Z",
            "claude-sonnet-4-5",
            "E:/work/demo",
            [1000, 200, 0, 0],
            "r1"
        )
    );
    let codex_init = format!(
        "{}\n{}\n",
        codex_turn("2027-01-15T01:00:00Z", "gpt-5", "E:/work/demo"),
        codex_total_line("2027-01-15T01:05:00Z", 500, 100, 0, 150)
    );

    world.put_file(&claude_path, line1.as_bytes(), NOW_MS - 10_000);
    world.put_file(&codex_path, codex_init.as_bytes(), NOW_MS - 10_000);

    let first = scan_world(&world, Arc::clone(&world.timer) as Arc<_>, Index::default(), default_options());
    assert!(first.changed);
    assert_eq!(first.parsed_files, 2);
    assert_eq!(first.index.days[TODAY_KEY].claude.total(), 1200);
    assert_eq!(first.index.days[TODAY_KEY].codex.total(), 650);

    world.fs.clear_reads();
    let second = scan_world(&world, Arc::clone(&world.timer) as Arc<_>, first.index.clone(), default_options());
    assert!(!second.changed);
    assert!(world.fs.reads().is_empty());

    let appended_codex = format!(
        "{codex_init}{}\n",
        codex_total_line("2027-01-15T02:00:00Z", 900, 150, 0, 250)
    );
    world.put_file(&codex_path, appended_codex.as_bytes(), NOW_MS - 5_000);
    world.fs.clear_reads();

    let third = scan_world(&world, Arc::clone(&world.timer) as Arc<_>, second.index, default_options());
    assert!(third.changed);
    let reads = world.fs.reads();
    assert_eq!(reads.len(), 1);
    assert_eq!(reads[0].0, codex_path);
    assert_eq!(reads[0].1, codex_init.len() as u64);
    assert_eq!(third.index.days[TODAY_KEY].codex.total(), 1150);

    let loaded = poll_ready(open(db_proxy(&world))).expect("open db");
    let diff = loaded.saved.diff(&third.index);
    poll_ready(persist(db_proxy(&world), loaded.db, diff)).expect("persist db");
    let reopened = poll_ready(open(db_proxy(&world))).expect("reopen db");
    assert_eq!(reopened.index.days, third.index.days);

    world.fs.clear_reads();
    let after_restart = scan_world(&world, Arc::clone(&world.timer) as Arc<_>, reopened.index, default_options());
    assert!(!after_restart.changed);
    assert!(world.fs.reads().is_empty());

    let shorter = format!(
        "{}\n",
        claude_line(
            "2027-01-15T03:00:00Z",
            "claude-sonnet-4-5",
            "E:/w",
            [300, 100, 0, 0],
            "s"
        )
    );
    assert!(shorter.len() < line1.len());
    world.put_file(&claude_path, shorter.as_bytes(), NOW_MS - 1_000);
    world.fs.clear_reads();

    let fourth = scan_world(&world, Arc::clone(&world.timer) as Arc<_>, after_restart.index, default_options());
    assert_eq!(world.fs.reads()[0].1, 0);
    assert_eq!(fourth.index.days[TODAY_KEY].claude.total(), 400);
}

#[test]
fn an_index_saved_with_text_keys_neither_counts_a_message_twice_nor_drops_one() {
    let world = World::new();
    let path = format!("{HOME_DIR}/.claude/projects/demo/long.jsonl");
    let fork = format!("{HOME_DIR}/.claude/projects/demo/fork.jsonl");
    let said_at = "2027-01-15T01:00:00Z";
    let line = |id: &str| {
        let line = claude_line(said_at, "claude-sonnet-4-5", "E:/work/demo", [1_000, 200, 0, 0], id);
        format!("{line}\n")
    };
    let known = line("r00");
    let keys: Vec<String> = (0..100).map(|n| format!("msg_r{n:02}:r{n:02}")).collect();
    let saved = json!({
        "source": "claude",
        "offset": known.len(),
        "size": known.len(),
        "mtimeMs": NOW_MS - 10_000,
        "claude": { "cwd": "E:/work/demo" },
        "codex": { "model": null, "cwd": null, "totals": null },
        "seenKeys": keys,
        "days": { "2027-01-15": { "input": 1_000, "output": 200, "cacheWrite": 0, "cacheRead": 0 } },
        "recent": [{
            "atMs": parse_timestamp_ms(said_at),
            "model": "claude-sonnet-4-5",
            "cwd": "E:/work/demo",
            "tokens": { "input": 1_000, "output": 200, "cacheWrite": 0, "cacheWriteHour": 0, "cacheRead": 0 },
            "fast": false,
            "costUsd": null,
            "key": "msg_r00:r00"
        }]
    });
    let mut index = Index::default();
    index.upsert_file(path.clone(), TrackedFile::from_json(&saved.to_string()).expect("old row"));
    world.put_file(&path, format!("{known}{known}{}", line("new")), NOW_MS - 5_000);
    world.put_file(&fork, known, NOW_MS - 5_000);

    let scanned = scan_world(&world, Arc::clone(&world.timer) as Arc<_>, index, default_options()).index;
    assert_eq!(scanned.files[&path].days[TODAY_KEY].total(), 2_400);
    assert_eq!(scanned.files[&path].seen_keys.len(), 101);
    let periods = agent_cost::day::periods(NOW_MS as i64, 480);
    let report = scanned.cost_report(&built_in(), periods, true, true);
    assert!((report.claude.today - 0.012).abs() < 1e-9, "{}", report.claude.today);

    let loaded = poll_ready(open(db_proxy(&world))).expect("open db");
    let diff = loaded.saved.diff(&scanned);
    poll_ready(persist(db_proxy(&world), loaded.db, diff)).expect("persist db");
    let reopened = poll_ready(open(db_proxy(&world))).expect("reopen db");
    assert_eq!(reopened.index.files, scanned.files);
    assert!(reopened.saved.diff(&reopened.index).statements.is_empty());

    let again = scan_world(&world, Arc::clone(&world.timer) as Arc<_>, scanned.clone(), default_options()).index;
    assert!(Arc::ptr_eq(&again.files[&path], &scanned.files[&path]));
}

#[test]
fn a_history_written_again_into_the_same_file_is_counted_once() {
    let world = World::new();
    let path = format!("{HOME_DIR}/.claude/projects/demo/again.jsonl");
    let said: String = (0..500)
        .map(|n| {
            let line = claude_line(
                "2027-01-15T01:00:00Z",
                "claude-sonnet-4-5",
                "E:/work/demo",
                [10, 2, 0, 0],
                &format!("r{n}"),
            );
            format!("{line}\n")
        })
        .collect();
    world.put_file(&path, said.repeat(2).as_bytes(), NOW_MS - 5_000);

    let scanned = scan_world(&world, Arc::clone(&world.timer) as Arc<_>, Index::default(), default_options()).index;
    assert_eq!(scanned.files[&path].days[TODAY_KEY].total(), 500 * 12);
}

#[test]
fn oversized_32mb_line_is_skipped_with_pacing_and_unfinished_oversized_tail_waits_for_newline() {
    let world = World::new();
    let path = format!("{HOME_DIR}/.claude/projects/huge/big.jsonl");
    let before = claude_line(
        "2027-01-15T01:00:00Z",
        "claude-sonnet-4-5",
        "E:/work/huge",
        [100, 50, 0, 0],
        "before",
    );
    let after = claude_line(
        "2027-01-15T02:00:00Z",
        "claude-sonnet-4-5",
        "E:/work/huge",
        [300, 100, 0, 0],
        "after",
    );
    let huge_len = (MAX_LINE_BYTES as usize) + 128 * 1024;

    let mut content = Vec::with_capacity(before.len() + huge_len + 16);
    content.extend_from_slice(before.as_bytes());
    content.push(b'\n');
    let second_line_offset = content.len() as u64;
    content.resize(content.len() + huge_len, b'x');
    world.put_file(&path, content.clone(), NOW_MS - 5_000);

    let timer = Arc::new(FakeTimer::default());
    let first = scan_world(&world, Arc::clone(&timer) as Arc<_>, Index::default(), default_options());
    assert_eq!(first.index.days[TODAY_KEY].claude.total(), 150);
    assert_eq!(first.index.files[&path].offset, second_line_offset);
    assert!(!timer.waits().is_empty());

    content.push(b'\n');
    content.extend_from_slice(after.as_bytes());
    content.push(b'\n');
    world.put_file(&path, content, NOW_MS - 2_000);

    let second = scan_world(&world, Arc::clone(&timer) as Arc<_>, first.index, default_options());
    assert_eq!(second.index.days[TODAY_KEY].claude.total(), 550);
}

#[test]
fn codex_archived_sessions_count_dedup_uuid_against_live_and_skip_zst_safely() {
    let world = World::new();
    let shared_uuid = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
    let archive_only_uuid = "11111111-2222-3333-4444-666666666666";
    let zst_only_uuid = "99999999-8888-7777-6666-555555555555";

    let live_file = format!(
        "{HOME_DIR}/.codex/sessions/2027/01/15/rollout-2027-01-15T01-00-00-{shared_uuid}.jsonl"
    );
    let dup_archive = format!(
        "{HOME_DIR}/.codex/archived_sessions/archived-renamed-{shared_uuid}.jsonl"
    );
    let unique_archive = format!(
        "{HOME_DIR}/.codex/archived_sessions/rollout-2027-01-15-{archive_only_uuid}.jsonl"
    );
    let twin_zst = format!(
        "{HOME_DIR}/.codex/archived_sessions/rollout-2027-01-15-{archive_only_uuid}.jsonl.zst"
    );
    let standalone_zst = format!(
        "{HOME_DIR}/.codex/archived_sessions/rollout-2027-01-14-{zst_only_uuid}.jsonl.zst"
    );

    let live_body = format!(
        "{}\n{}\n",
        codex_turn("2027-01-15T02:00:00Z", "gpt-5", "E:/work/live"),
        codex_last_line("2027-01-15T02:01:00Z", 1000, 0, 0, 500)
    );
    let archive_body = format!(
        "{}\n{}\n",
        codex_turn("2027-01-15T03:00:00Z", "gpt-5", "E:/work/archived"),
        codex_last_line("2027-01-15T03:01:00Z", 2000, 0, 0, 400)
    );

    world.put_file(&live_file, live_body.as_bytes(), NOW_MS - 3_000);
    world.put_file(&dup_archive, live_body.as_bytes(), NOW_MS - 3_000);
    world.put_file(&unique_archive, archive_body.as_bytes(), NOW_MS - 2_000);
    world.put_file(&twin_zst, b"\x28\xb5\x2f\xfdcompressed", NOW_MS - 2_000);
    world.put_file(&standalone_zst, b"\x28\xb5\x2f\xfdcompressed", NOW_MS - 2_000);

    let outcome = scan_world(&world, Arc::clone(&world.timer) as Arc<_>, Index::default(), default_options());
    assert!(outcome.problem.is_none());
    assert_eq!(outcome.parsed_files, 2);
    assert_eq!(outcome.index.days[TODAY_KEY].codex.total(), 3900);

    let report = outcome.index.cost_report(
        &built_in(),
        agent_cost::day::periods(NOW_MS as i64, 480),
        true,
        true,
    );
    assert!(report.codex.today > 0.0);
    assert_eq!(report.breakdown.by_project.len(), 2);
}

#[test]
fn deleted_log_freezes_past_days_drops_today_and_caps_enforce_limits() {
    let world = World::new();
    let path = format!("{HOME_DIR}/.claude/projects/p1/s1.jsonl");
    let body = format!(
        "{}\n{}\n",
        claude_line(
            "2027-01-13T04:00:00Z",
            "claude-sonnet-4-5",
            "E:/work/p1",
            [1000, 500, 0, 0],
            "old1"
        ),
        claude_line(
            "2027-01-15T04:00:00Z",
            "claude-sonnet-4-5",
            "E:/work/p1",
            [2000, 500, 0, 0],
            "today1"
        )
    );
    world.put_file(&path, body.as_bytes(), NOW_MS - 4_000);

    let first = scan_world(&world, Arc::clone(&world.timer) as Arc<_>, Index::default(), default_options());
    assert_eq!(first.index.days["2027-01-13"].claude.total(), 1500);
    assert_eq!(first.index.days[TODAY_KEY].claude.total(), 2500);

    world.fs.remove_file(&path);
    let second = scan_world(&world, Arc::clone(&world.timer) as Arc<_>, first.index, default_options());
    assert!(second.index.files.is_empty());
    assert_eq!(second.index.frozen["2027-01-13"].claude.total(), 1500);
    assert_eq!(second.index.days["2027-01-13"].claude.total(), 1500);
    assert!(!second.index.days.contains_key(TODAY_KEY));

    let mut capped = Index::default();
    let too_old = shift_date(TODAY_KEY, -405);
    capped.frozen.insert(
        too_old.clone(),
        DayTokens {
            claude: TokenCounts {
                input: 999,
                ..TokenCounts::default()
            },
            codex: TokenCounts::default(),
        },
    );
    for idx in 0..5 {
        let day = shift_date(TODAY_KEY, -(idx + 1));
        let mut tracked = TrackedFile {
            source: AgentSource::Claude,
            mtime_ms: i64::from(idx) * 1000,
            size: 100,
            offset: 100,
            ..TrackedFile::default()
        };
        tracked.days.insert(
            day,
            TokenCounts {
                input: 100,
                output: 50,
                ..TokenCounts::default()
            },
        );
        capped.upsert_file(format!("C:/fake/f_{idx}.jsonl"), tracked);
    }
    capped.prune(TODAY_KEY, 0, 2, 1024 * 1024);
    assert!(!capped.frozen.contains_key(&too_old));
    assert_eq!(capped.files.len(), 2);
    assert_eq!(capped.frozen.len(), 3);

    for idx in 10..40 {
        let day = shift_date(TODAY_KEY, -idx);
        capped.frozen.insert(
            day,
            DayTokens {
                claude: TokenCounts {
                    input: 500,
                    output: 500,
                    cache_write: 500,
                    cache_read: 500,
                },
                codex: TokenCounts::default(),
            },
        );
    }
    capped.rebuild_days();
    capped.enforce_byte_cap(750);
    assert!(capped.serialized_history_len() <= 750);
}

#[test]
fn large_batch_of_30_files_yields_between_batches_via_pace() {
    let world = World::new();
    for idx in 0..30 {
        let path = format!("{HOME_DIR}/.claude/projects/many/s_{idx:02}.jsonl");
        let line = format!(
            "{}\n",
            claude_line(
                "2027-01-15T01:00:00Z",
                "claude-sonnet-4-5",
                "E:/work/many",
                [10, 10, 0, 0],
                &format!("r_{idx}")
            )
        );
        world.put_file(&path, line.as_bytes(), NOW_MS - 1_000);
    }
    let timer = Arc::new(FakeTimer::default());
    let outcome = scan_world(&world, Arc::clone(&timer) as Arc<_>, Index::default(), default_options());
    assert_eq!(outcome.parsed_files, 30);
    assert!(!timer.waits().is_empty());
}

#[test]
fn compact_tokens_share_sum_100_heatmap_january_stub_fix_and_narrow_weeks_work() {
    assert_eq!(format_compact_tokens(0), "0");
    assert_eq!(format_compact_tokens(999), "999");
    assert_eq!(format_compact_tokens(1_000), "1K");
    assert_eq!(format_compact_tokens(1_250), "1.3K");
    assert_eq!(format_compact_tokens(999_950), "1M");
    assert_eq!(format_compact_tokens(1_500_000), "1.5M");
    assert_eq!(format_compact_tokens(999_950_000), "1B");
    assert_eq!(format_compact_tokens(2_400_000_000), "2.4B");

    let days = vec![
        TokenHistoryDay {
            date: TODAY_KEY.to_owned(),
            claude: TokenCounts {
                input: 1,
                ..TokenCounts::default()
            },
            codex: TokenCounts {
                input: 2,
                ..TokenCounts::default()
            },
        },
        TokenHistoryDay {
            date: shift_date(TODAY_KEY, -5),
            claude: TokenCounts {
                input: 997,
                ..TokenCounts::default()
            },
            codex: TokenCounts::default(),
        },
        TokenHistoryDay {
            date: shift_date(TODAY_KEY, -20),
            claude: TokenCounts::default(),
            codex: TokenCounts {
                input: 2_000,
                ..TokenCounts::default()
            },
        },
        TokenHistoryDay {
            date: shift_date(TODAY_KEY, -200),
            claude: TokenCounts {
                input: 3_000,
                ..TokenCounts::default()
            },
            codex: TokenCounts::default(),
        },
    ];
    let ov = compute_overview(&days, TODAY_KEY);
    assert_eq!((ov.day, ov.week, ov.month, ov.year), (3, 1_000, 3_000, 6_000));

    let share_1d = compute_share(&days, TODAY_KEY, TokenRange::Day);
    assert_eq!(
        share_1d.slices.iter().map(|s| s.percent).sum::<u32>(),
        100
    );
    let share_1w = compute_share(&days, TODAY_KEY, TokenRange::Week);
    assert_eq!(share_1w.slices[0].percent, 99);
    assert_eq!(share_1w.slices[1].percent, 1);

    let grid = build_heatmap_grid(&days, "2026-12-26", 53);
    assert_eq!(grid.cells.len(), 53 * 7);
    assert_eq!(grid.month_labels[0].month, 1);

    assert_eq!(visible_heatmap_weeks(0), MAX_HEATMAP_WEEKS);
    assert_eq!(visible_heatmap_weeks(640), MAX_HEATMAP_WEEKS);
    assert_eq!(visible_heatmap_weeks(180), 18);
    assert_eq!(visible_heatmap_weeks(80), MIN_HEATMAP_WEEKS);
}

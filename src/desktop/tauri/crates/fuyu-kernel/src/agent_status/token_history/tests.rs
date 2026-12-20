use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Duration,
};

use chrono::{Duration as Days, Local, NaiveDate, TimeZone};

use super::{
    read,
    scan::sync_store,
    store::{
        cutoff_date_key, format_date, local_date, DayTokens, FileRecord, HistoryStore, TokenCounts,
        TokenSource, HISTORY_FILE_NAME, KEEP_DAYS, MAX_HISTORY_BYTES,
    },
    SCAN_INTERVAL_MS,
};

static COUNTER: AtomicU64 = AtomicU64::new(1);

fn temp_dir(label: &str) -> PathBuf {
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "fuyu-token-history-{label}-{}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn local_rfc3339(date: NaiveDate, hour: u32, min: u32, sec: u32) -> (String, i64) {
    let dt = Local
        .from_local_datetime(&date.and_hms_opt(hour, min, sec).unwrap())
        .earliest()
        .unwrap();
    (dt.to_rfc3339(), dt.timestamp_millis())
}

fn claude_line(id: &str, req: &str, at: &str, counts: [u64; 5]) -> String {
    let [input, output, cw, cwh, cr] = counts;
    let total_cw = cw + cwh;
    format!(
        r#"{{"type":"assistant","timestamp":"{at}","requestId":"{req}","message":{{"id":"{id}","model":"claude-opus-5-5","usage":{{"input_tokens":{input},"output_tokens":{output},"cache_creation_input_tokens":{total_cw},"cache_read_input_tokens":{cr},"cache_creation":{{"ephemeral_1h_input_tokens":{cwh},"ephemeral_5m_input_tokens":{cw}}}}}}}}}"#
    )
}

fn codex_line(at: &str, total: [u64; 4], last: [u64; 4]) -> String {
    let [total_in, cached, written, out] = total;
    let [last_in, last_cached, last_written, last_out] = last;
    format!(
        r#"{{"timestamp":"{at}","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{total_in},"cached_input_tokens":{cached},"cache_write_input_tokens":{written},"output_tokens":{out}}},"last_token_usage":{{"input_tokens":{last_in},"cached_input_tokens":{last_cached},"cache_write_input_tokens":{last_written},"output_tokens":{last_out}}}}}}}}}"#
    )
}

fn write_claude_log(home: &Path, rel: &str, lines: &[String]) -> PathBuf {
    let path = home.join(".claude").join("projects").join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut body = lines.join("\n");
    body.push('\n');
    fs::write(&path, body).unwrap();
    path
}

fn write_codex_log(home: &Path, rel: &str, lines: &[String]) -> PathBuf {
    let path = home.join(".codex").join("sessions").join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut body = lines.join("\n");
    body.push('\n');
    fs::write(&path, body).unwrap();
    path
}

#[test]
fn local_date_buckets_split_across_local_midnight_and_dedup_claude_requests() {
    let root = temp_dir("midnight");
    let home = root.join("home");
    let today = Local::now().date_naive();
    let yesterday = today - Days::days(1);
    let (before_mid, _) = local_rfc3339(yesterday, 23, 55, 0);
    let (after_mid, now_ms) = local_rfc3339(today, 0, 5, 0);

    write_claude_log(
        &home,
        "proj/a.jsonl",
        &[
            claude_line("m1", "r1", &before_mid, [100, 50, 20, 30, 10]),
            claude_line("m1", "r1", &before_mid, [100, 50, 20, 30, 10]),
            claude_line("m2", "r2", &after_mid, [200, 80, 10, 5, 40]),
        ],
    );
    write_codex_log(
        &home,
        "2026/b.jsonl",
        &[
            codex_line(&before_mid, [1000, 600, 100, 25], [1000, 600, 100, 25]),
            codex_line(&after_mid, [1500, 800, 100, 45], [500, 200, 0, 20]),
        ],
    );

    let mut store = HistoryStore::new();
    let parsed = sync_store(&mut store, &home, now_ms, 100);
    assert_eq!(parsed, 2);

    let y_key = format_date(yesterday);
    let t_key = format_date(today);
    assert_eq!(
        store.days.get(&y_key),
        Some(&DayTokens {
            claude: TokenCounts { input: 100, output: 50, cache_write: 50, cache_read: 10 },
            codex: TokenCounts { input: 300, output: 25, cache_write: 100, cache_read: 600 },
        })
    );
    assert_eq!(
        store.days.get(&t_key),
        Some(&DayTokens {
            claude: TokenCounts { input: 200, output: 80, cache_write: 15, cache_read: 40 },
            codex: TokenCounts { input: 300, output: 20, cache_write: 0, cache_read: 200 },
        })
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn incremental_scan_skips_unchanged_files_and_recomputes_grown_files() {
    let root = temp_dir("incremental");
    let home = root.join("home");
    let today = Local::now().date_naive();
    let (at1, now_ms) = local_rfc3339(today, 10, 0, 0);
    let (at2, _) = local_rfc3339(today, 10, 5, 0);

    let line1 = claude_line("m1", "r1", &at1, [120, 30, 0, 0, 50]);
    let log = write_claude_log(&home, "proj/s1.jsonl", std::slice::from_ref(&line1));

    let mut store = HistoryStore::new();
    assert_eq!(sync_store(&mut store, &home, now_ms, 100), 1);
    assert_eq!(sync_store(&mut store, &home, now_ms + 1_000, 100), 0);

    let line2 = claude_line("m2", "r2", &at2, [80, 20, 10, 0, 150]);
    fs::write(&log, format!("{line1}\n{line2}\n")).unwrap();

    assert_eq!(sync_store(&mut store, &home, now_ms + 2_000, 100), 1);
    let t_key = format_date(today);
    assert_eq!(
        store.days.get(&t_key).unwrap().claude,
        TokenCounts { input: 200, output: 50, cache_write: 10, cache_read: 200 }
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn deleting_log_file_keeps_past_days_frozen_and_drops_today_contribution() {
    let root = temp_dir("deleted");
    let home = root.join("home");
    let fuyu = root.join("fuyu");
    let today = Local::now().date_naive();
    let yesterday = today - Days::days(1);
    let (at_y, _) = local_rfc3339(yesterday, 14, 0, 0);
    let (at_t, now_ms) = local_rfc3339(today, 9, 0, 0);

    let log = write_claude_log(
        &home,
        "proj/old.jsonl",
        &[
            claude_line("m1", "r1", &at_y, [500, 100, 25, 0, 300]),
            claude_line("m2", "r2", &at_t, [70, 30, 0, 0, 10]),
        ],
    );

    let mut store = HistoryStore::new();
    sync_store(&mut store, &home, now_ms, 100);
    let y_key = format_date(yesterday);
    let t_key = format_date(today);
    assert!(store.days.contains_key(&y_key));
    assert!(store.days.contains_key(&t_key));

    fs::remove_file(&log).unwrap();
    sync_store(&mut store, &home, now_ms + 5_000, 100);
    assert_eq!(
        store.days.get(&y_key).unwrap().claude,
        TokenCounts { input: 500, output: 100, cache_write: 25, cache_read: 300 }
    );
    assert!(!store.days.contains_key(&t_key));
    assert!(store.files.is_empty());

    store.save(&fuyu, MAX_HISTORY_BYTES).unwrap();
    let reloaded = HistoryStore::load(&fuyu);
    assert_eq!(reloaded.days.get(&y_key), store.days.get(&y_key));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn prunes_days_beyond_400_and_enforces_file_entry_and_byte_caps() {
    let root = temp_dir("caps");
    let fuyu = root.join("fuyu");
    let today = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
    let too_old = format_date(today - Days::days(KEEP_DAYS));
    let boundary = cutoff_date_key(today);
    let today_key = format_date(today);

    let mut store = HistoryStore::new();
    store.frozen.insert(
        too_old.clone(),
        DayTokens {
            claude: TokenCounts { input: 999, output: 0, cache_write: 0, cache_read: 0 },
            codex: TokenCounts::default(),
        },
    );
    for idx in 0..5u64 {
        let mut days = BTreeMap::new();
        days.insert(
            if idx == 0 { boundary.clone() } else { today_key.clone() },
            TokenCounts { input: 100 + idx, output: 10, cache_write: 0, cache_read: 0 },
        );
        days.insert(
            too_old.clone(),
            TokenCounts { input: 50, output: 0, cache_write: 0, cache_read: 0 },
        );
        store.upsert_file(
            format!("/logs/session-long-path-name-{idx:04}.jsonl"),
            FileRecord {
                source: TokenSource::Claude,
                len: 1024 + idx,
                mtime_ms: 1_000_000 + idx as i64 * 1000,
                days,
            },
        );
    }

    store.prune(today, 3);
    assert!(!store.days.contains_key(&too_old));
    assert!(store.days.contains_key(&boundary));
    assert!(store.days.contains_key(&today_key));
    assert!(store.files.len() <= 3);
    assert_eq!(store.days.get(&boundary).unwrap().claude.input, 100);
    assert_eq!(store.days.get(&today_key).unwrap().claude.input, 101 + 102 + 103 + 104);

    let expected_days = store.days.clone();
    let uncapped_len = serde_json::to_vec(&store).unwrap().len();
    assert!(uncapped_len > 750, "uncapped size should exceed byte cap, got {uncapped_len}");
    store.save(&fuyu, 750).unwrap();
    let saved_len = fs::metadata(fuyu.join(HISTORY_FILE_NAME)).unwrap().len() as usize;
    assert!(saved_len <= 750, "saved history should stay within byte cap, got {saved_len}");
    let reloaded = HistoryStore::load(&fuyu);
    assert_eq!(reloaded.days, expected_days);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn corrupted_or_unknown_version_history_file_falls_back_to_empty() {
    let root = temp_dir("corrupt");
    let fuyu = root.join("fuyu");
    fs::create_dir_all(&fuyu).unwrap();
    let file = fuyu.join(HISTORY_FILE_NAME);

    fs::write(&file, "{not valid json").unwrap();
    assert!(HistoryStore::load(&fuyu).days.is_empty());

    fs::write(&file, r#"{"version":99,"days":{},"files":{}}"#).unwrap();
    assert!(HistoryStore::load(&fuyu).days.is_empty());

    fs::write(
        &file,
        r#"{"version":1,"updatedAt":123,"frozen":{"bad-date":{"claude":{"input":10}},"2026-12-20":{"claude":{"input":42}}},"files":{}}"#,
    )
    .unwrap();
    let loaded = HistoryStore::load(&fuyu);
    assert_eq!(loaded.days.len(), 1);
    assert_eq!(loaded.days.get("2026-12-20").unwrap().claude.input, 42);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn background_read_persists_scanned_history_and_throttles_repeat_scans() {
    let root = temp_dir("bg-read");
    let home = root.join("home");
    let fuyu = root.join("fuyu");
    let now_ms = chrono::Utc::now().timestamp_millis();
    let today = local_date(now_ms).unwrap();
    let (at, _) = local_rfc3339(today, 8, 30, 0);

    write_claude_log(&home, "proj/bg.jsonl", &[claude_line("m1", "r1", &at, [321, 65, 10, 0, 99])]);

    let _initial = read(&home, Some(&fuyu), now_ms);
    let mut final_res = read(&home, Some(&fuyu), now_ms + 50);
    for _ in 0..80 {
        if !final_res.scanning {
            break;
        }
        thread::sleep(Duration::from_millis(25));
        final_res = read(&home, Some(&fuyu), now_ms + 100);
    }

    assert!(!final_res.scanning);
    assert_eq!(final_res.days.len(), 1);
    assert_eq!(final_res.days[0].claude.input, 321);
    assert!(fuyu.join(HISTORY_FILE_NAME).is_file());

    let throttled = read(&home, Some(&fuyu), now_ms + SCAN_INTERVAL_MS / 2);
    assert!(!throttled.scanning);

    let _ = fs::remove_dir_all(&root);
}

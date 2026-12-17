use std::{
    fs::{self, File},
    io::Cursor,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use ruzstd::encoding::{compress_to_vec, CompressionLevel};

use super::codex_files;
use super::ledger::{read_capped_line, Kind, Ledger};

const HOUR: i64 = 60 * 60 * 1000;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-cost-archive-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    dir
}

fn codex_log(input: u64) -> String {
    format!(
        concat!(
            "{{\"timestamp\":\"2026-11-30T09:00:00Z\",\"type\":\"session_meta\",\"payload\":{{\"cwd\":\"/work/alpha\"}}}}\n",
            "{{\"timestamp\":\"2026-11-30T09:05:00Z\",\"type\":\"turn_context\",\"payload\":{{\"model\":\"gpt-5.6-terra\"}}}}\n",
            "{{\"timestamp\":\"2026-11-30T10:05:00Z\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"token_count\",\"info\":{{\"last_token_usage\":{{\"input_tokens\":{input},\"cached_input_tokens\":0,\"output_tokens\":0}}}}}}}}\n"
        ),
        input = input
    )
}

fn write_zst(path: &Path, text: &str) {
    fs::write(path, compress_to_vec(text.as_bytes(), CompressionLevel::Fastest)).expect("write zst");
}

fn age(path: &Path, days: u64) {
    let file = File::options().write(true).open(path).expect("open");
    file.set_modified(SystemTime::now() - Duration::from_secs(days * 86_400)).expect("mtime");
}

fn inputs(ledger: &Ledger, files: &[(PathBuf, Kind)]) -> Vec<u64> {
    ledger.entries(Kind::Codex, files).iter().map(|entry| entry.tokens.input).collect()
}

fn since() -> i64 {
    crate::agent_status::parse_timestamp_ms("2026-11-30T00:00:00Z").expect("day") - HOUR
}

#[test]
fn archived_codex_sessions_in_the_window_are_listed_and_older_ones_are_not_opened() {
    let home = temp_dir("list");
    let live = home.join("sessions").join("2026").join("12").join("10");
    let archive = home.join("archived_sessions");
    fs::create_dir_all(&live).expect("live");
    fs::create_dir_all(&archive).expect("archive");
    fs::write(live.join("rollout-live.jsonl"), codex_log(1)).expect("live log");
    write_zst(&archive.join("rollout-recent.jsonl.zst"), &codex_log(2));
    write_zst(&archive.join("rollout-old.jsonl.zst"), &codex_log(3));
    age(&archive.join("rollout-old.jsonl.zst"), 40);
    fs::write(archive.join("notes.txt"), "x").expect("note");

    let since_ms = chrono::Utc::now().timestamp_millis() - 8 * 24 * HOUR;
    let names: Vec<String> = codex_files(&home, since_ms).iter().filter_map(|path| path.file_name()?.to_str().map(str::to_string)).collect();
    let _ = fs::remove_dir_all(&home);
    assert_eq!(names, vec!["rollout-live.jsonl", "rollout-recent.jsonl.zst"]);
}

#[test]
fn a_session_present_in_both_folders_is_read_once_from_the_live_one() {
    let home = temp_dir("dup");
    let live = home.join("sessions").join("2026").join("12").join("10");
    let archive = home.join("archived_sessions");
    fs::create_dir_all(&live).expect("live");
    fs::create_dir_all(&archive).expect("archive");
    fs::write(live.join("rollout-same.jsonl"), codex_log(1)).expect("live log");
    write_zst(&archive.join("rollout-same.jsonl.zst"), &codex_log(1));
    write_zst(&archive.join("rollout-other.jsonl.zst"), &codex_log(2));

    let files: Vec<(PathBuf, Kind)> = codex_files(&home, 0).into_iter().map(|path| (path, Kind::Codex)).collect();
    let mut ledger = Ledger::default();
    ledger.update(&files, since());
    let mut counted = inputs(&ledger, &files);
    counted.sort_unstable();
    let _ = fs::remove_dir_all(&home);
    assert_eq!(files.len(), 2);
    assert_eq!(counted, vec![1, 2]);
}

#[test]
fn an_archived_file_is_counted_and_not_decompressed_again_while_it_keeps_its_length() {
    let home = temp_dir("cache");
    let path = home.join("rollout-a.jsonl.zst");
    write_zst(&path, &codex_log(7));
    let length = fs::metadata(&path).expect("meta").len();
    let files = vec![(path.clone(), Kind::Codex)];
    let mut ledger = Ledger::default();
    ledger.update(&files, since());
    assert_eq!(inputs(&ledger, &files), vec![7]);

    fs::write(&path, vec![0u8; usize::try_from(length).expect("len")]).expect("junk of the same length");
    ledger.update(&files, since());
    assert_eq!(inputs(&ledger, &files), vec![7]);

    write_zst(&path, &(codex_log(7) + &codex_log(9)));
    ledger.update(&files, since());
    let mut fresh = Ledger::default();
    fresh.update(&files, since());
    let _ = fs::remove_dir_all(&home);
    assert!(inputs(&ledger, &files).contains(&9));
    assert_eq!(inputs(&ledger, &files), inputs(&fresh, &files));
}

#[test]
fn a_broken_archive_is_skipped_without_hurting_the_good_ones() {
    let home = temp_dir("broken");
    let good = home.join("rollout-good.jsonl.zst");
    let junk = home.join("rollout-junk.jsonl.zst");
    let cut = home.join("rollout-cut.jsonl.zst");
    write_zst(&good, &codex_log(5));
    fs::write(&junk, b"this is not a zstd stream").expect("junk");
    let whole = compress_to_vec(codex_log(6).as_bytes(), CompressionLevel::Fastest);
    fs::write(&cut, &whole[..whole.len() / 2]).expect("cut");
    let files: Vec<(PathBuf, Kind)> = [&good, &junk, &cut].into_iter().map(|path| (path.clone(), Kind::Codex)).collect();
    let mut ledger = Ledger::default();
    ledger.update(&files, since());
    ledger.update(&files, since());
    let counted = inputs(&ledger, &files);
    let _ = fs::remove_dir_all(&home);
    assert_eq!(counted, vec![5]);
}

#[test]
fn a_line_over_the_cap_is_skipped_and_the_next_line_is_still_read() {
    let mut reader = Cursor::new(b"short\nthis line is far too long for the cap\nnext\n".to_vec());
    let mut bytes = Vec::new();
    let mut seen = Vec::new();
    loop {
        bytes.clear();
        let read = read_capped_line(&mut reader, &mut bytes, 10).expect("read");
        if read == 0 {
            break;
        }
        seen.push(String::from_utf8_lossy(&bytes).into_owned());
    }
    assert_eq!(seen, vec!["short\n", "", "next\n"]);
}

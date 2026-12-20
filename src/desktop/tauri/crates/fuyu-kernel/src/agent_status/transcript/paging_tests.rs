use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use super::{paging::last_scan_start_for_test, tail_before_in, tail_in, TranscriptBlock, TranscriptTail};

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("fuyu-paging-{label}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn line(index: usize, with_uuid: bool, pad: usize) -> String {
    let body = format!("message {index} {}", "x".repeat(pad));
    let uuid = if with_uuid { format!(r#""uuid":"id-{index}","#) } else { String::new() };
    if index % 2 == 1 {
        format!(r#"{{"type":"user",{uuid}"message":{{"role":"user","content":"{body}"}}}}"#)
    } else {
        format!(r#"{{"type":"assistant",{uuid}"message":{{"role":"assistant","content":[{{"type":"text","text":"{body}"}}]}}}}"#)
    }
}

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

struct Fixture {
    _serial: MutexGuard<'static, ()>,
    root: PathBuf,
    home: PathBuf,
    app: PathBuf,
    file: PathBuf,
}

fn fixture(label: &str, count: usize, with_uuid: bool, pad: usize) -> Fixture {
    let serial = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let root = temp_dir(label);
    let home = root.join("home");
    let app = root.join("app");
    let proj = home.join(".claude").join("projects").join("p");
    fs::create_dir_all(&proj).unwrap();
    let file = proj.join("big-1.jsonl");
    let mut text = String::new();
    for index in 1..=count {
        text.push_str(&line(index, with_uuid, pad));
        text.push('\n');
    }
    fs::write(&file, text).unwrap();
    Fixture { _serial: serial, root, home, app, file }
}

impl Fixture {
    fn latest(&self, limit: usize) -> TranscriptTail {
        tail_in(&self.home, &self.app, &self.app, "claudeCode", "big-1", Some(limit), None).unwrap()
    }

    fn before(&self, before: u64, limit: usize) -> TranscriptTail {
        tail_before_in(&self.home, &self.app, &self.app, "claudeCode", "big-1", Some(limit), &before.to_string()).unwrap()
    }

    fn after(&self, after: u64, limit: usize) -> TranscriptTail {
        tail_in(&self.home, &self.app, &self.app, "claudeCode", "big-1", Some(limit), Some(&after.to_string())).unwrap()
    }

    fn append(&self, from: usize, to: usize, pad: usize) {
        let mut handle = OpenOptions::new().append(true).open(&self.file).unwrap();
        for index in from..=to {
            writeln!(handle, "{}", line(index, true, pad)).unwrap();
        }
    }
}

fn seqs(tail: &TranscriptTail) -> Vec<u64> {
    tail.messages.iter().map(|item| item.seq).collect()
}

#[test]
fn before_pages_a_small_file_back_to_the_first_message() {
    let fx = fixture("small", 30, true, 10);
    let latest = fx.latest(10);
    assert_eq!(seqs(&latest), (21..=30).collect::<Vec<_>>());
    assert!(latest.has_more);
    let second = fx.before(21, 10);
    assert_eq!(seqs(&second), (11..=20).collect::<Vec<_>>());
    assert!(second.has_more);
    let third = fx.before(11, 10);
    assert_eq!(seqs(&third), (1..=10).collect::<Vec<_>>());
    assert!(!third.has_more);
    let beyond = fx.before(1, 10);
    assert!(beyond.messages.is_empty());
    assert!(!beyond.has_more);
    let past_end = fx.before(500, 5);
    assert_eq!(seqs(&past_end), (26..=30).collect::<Vec<_>>());
    assert!(tail_before_in(&fx.home, &fx.app, &fx.app, "claudeCode", "big-1", None, "abc").is_err());
    let _ = fs::remove_dir_all(&fx.root);
}

#[test]
fn before_on_a_file_over_one_megabyte_has_stable_gapless_seq_and_no_duplicates() {
    let fx = fixture("large", 6000, true, 1100);
    assert!(fs::metadata(&fx.file).unwrap().len() > 1024 * 1024);
    let latest = fx.latest(50);
    assert_eq!(seqs(&latest), (5951..=6000).collect::<Vec<_>>());
    assert!(latest.has_more);
    assert_eq!(latest.next_cursor.as_deref(), Some("6000"));

    let mut collected: Vec<u64> = seqs(&latest);
    let mut ids: Vec<String> = latest.messages.iter().map(|item| item.id.clone()).collect();
    let mut oldest = collected[0];
    let mut pages = 0;
    loop {
        let page = fx.before(oldest, 200);
        pages += 1;
        if page.messages.is_empty() {
            assert!(!page.has_more);
            break;
        }
        let page_seqs = seqs(&page);
        assert_eq!(*page_seqs.last().unwrap(), oldest - 1);
        assert!(page_seqs.windows(2).all(|pair| pair[1] == pair[0] + 1));
        oldest = page_seqs[0];
        ids.extend(page.messages.iter().map(|item| item.id.clone()));
        collected.extend(page_seqs);
        if !page.has_more {
            break;
        }
    }
    assert_eq!(oldest, 1);
    assert_eq!(pages, 30);
    collected.sort_unstable();
    assert_eq!(collected, (1..=6000).collect::<Vec<_>>());
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 6000);
    let _ = fs::remove_dir_all(&fx.root);
}

#[test]
fn new_messages_while_paging_keep_earlier_seq_and_arrive_through_the_after_cursor() {
    let fx = fixture("grow", 5000, true, 1100);
    let latest = fx.latest(100);
    assert_eq!(seqs(&latest)[0], 4901);
    let before_growth = fx.before(4901, 100);
    assert_eq!(seqs(&before_growth), (4801..=4900).collect::<Vec<_>>());

    fx.append(5001, 5300, 1100);
    let after_growth = fx.before(4901, 100);
    assert_eq!(seqs(&after_growth), seqs(&before_growth));
    assert_eq!(after_growth.messages[0].id, before_growth.messages[0].id);

    let fresh = fx.after(5000, 50);
    assert_eq!(seqs(&fresh), (5001..=5050).collect::<Vec<_>>());
    assert!(fresh.has_more);
    let rest = fx.after(5250, 100);
    assert_eq!(seqs(&rest), (5251..=5300).collect::<Vec<_>>());
    assert!(!rest.has_more);
    assert_eq!(rest.next_cursor.as_deref(), Some("5300"));
    let none = fx.after(5300, 10);
    assert!(none.messages.is_empty());
    assert_eq!(none.next_cursor.as_deref(), Some("5300"));
    assert_eq!(seqs(&fx.latest(3)), vec![5298, 5299, 5300]);
    let _ = fs::remove_dir_all(&fx.root);
}

#[test]
fn a_file_that_grows_past_one_megabyte_keeps_the_same_seq_for_old_and_new_messages() {
    let fx = fixture("cross", 700, true, 1000);
    assert!(fs::metadata(&fx.file).unwrap().len() < 1024 * 1024);
    let small = fx.latest(3);
    assert_eq!(seqs(&small), vec![698, 699, 700]);
    let small_ids: Vec<String> = small.messages.iter().map(|item| item.id.clone()).collect();
    fx.append(701, 1600, 1000);
    assert!(fs::metadata(&fx.file).unwrap().len() > 1024 * 1024);
    assert_eq!(seqs(&fx.latest(3)), vec![1598, 1599, 1600]);
    let same = fx.before(701, 3);
    assert_eq!(seqs(&same), vec![698, 699, 700]);
    assert_eq!(same.messages.iter().map(|item| item.id.clone()).collect::<Vec<_>>(), small_ids);
    assert_eq!(seqs(&fx.after(700, 2)), vec![701, 702]);
    let _ = fs::remove_dir_all(&fx.root);
}

#[test]
fn fallback_ids_stay_unique_across_chunks_of_a_large_file() {
    let fx = fixture("ids", 5000, false, 1100);
    let mut ids = Vec::new();
    let mut oldest = 5001;
    while oldest > 1 {
        let page = fx.before(oldest, 200);
        for message in &page.messages {
            assert_eq!(message.id, format!("claude-{}", message.seq));
        }
        ids.extend(page.messages.iter().map(|item| item.id.clone()));
        oldest = page.messages[0].seq;
    }
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 5000);
    let _ = fs::remove_dir_all(&fx.root);
}

impl Fixture {
    fn rewrite(&self, keep: usize, count: usize, pad: usize) {
        let mut text = String::new();
        for index in 1..=count {
            text.push_str(&line(index, true, if index <= keep { 1100 } else { pad }));
            text.push('\n');
        }
        fs::write(&self.file, text).unwrap();
    }
}

fn texts(tail: &TranscriptTail) -> Vec<String> {
    tail.messages
        .iter()
        .flat_map(|item| item.blocks.iter())
        .filter_map(|block| match block {
            TranscriptBlock::Text { text } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn expected_text(index: usize, pad: usize) -> String {
    format!("message {index} {}", "x".repeat(pad))
}

#[test]
fn a_file_overwritten_with_longer_unrelated_content_is_reindexed_not_paged_from_the_old_index() {
    let fx = fixture("overwrite", 3000, true, 1100);
    let old_len = fs::metadata(&fx.file).unwrap().len();
    assert_eq!(seqs(&fx.latest(50))[0], 2951);
    assert_eq!(seqs(&fx.before(2951, 50))[0], 2901);

    fx.rewrite(0, 4200, 1300);
    assert!(fs::metadata(&fx.file).unwrap().len() > old_len);
    let latest = fx.latest(50);
    assert_eq!(seqs(&latest), (4151..=4200).collect::<Vec<_>>());
    assert_eq!(texts(&latest).last().unwrap(), &expected_text(4200, 1300));
    let older = fx.before(4151, 50);
    assert_eq!(seqs(&older), (4101..=4150).collect::<Vec<_>>());
    assert!(texts(&older).iter().zip(4101..).all(|(text, index)| text == &expected_text(index, 1300)));
    let _ = fs::remove_dir_all(&fx.root);
}

#[test]
fn an_overwrite_that_keeps_the_start_reuses_only_the_chunks_that_still_match() {
    let fx = fixture("keepstart", 3000, true, 1100);
    assert_eq!(seqs(&fx.latest(20))[0], 2981);

    fx.rewrite(1500, 4200, 1300);
    let latest = fx.latest(20);
    assert_eq!(seqs(&latest), (4181..=4200).collect::<Vec<_>>());
    assert_eq!(texts(&latest).last().unwrap(), &expected_text(4200, 1300));
    let scan_from = last_scan_start_for_test(&fx.file).unwrap();
    assert!(scan_from > 0, "the unchanged start should still be reused");
    assert!(scan_from < 1500 * 1150, "chunks past the first difference must be scanned again");
    let middle = fx.before(1501, 10);
    assert_eq!(seqs(&middle), (1491..=1500).collect::<Vec<_>>());
    assert_eq!(texts(&middle)[0], expected_text(1491, 1100));
    let after_junction = fx.after(1500, 3);
    assert_eq!(texts(&after_junction), (1501..=1503).map(|index| expected_text(index, 1300)).collect::<Vec<_>>());
    let _ = fs::remove_dir_all(&fx.root);
}

#[test]
fn appending_keeps_the_index_and_only_the_open_tail_is_scanned_again() {
    let fx = fixture("append", 5000, true, 1100);
    let before_len = fs::metadata(&fx.file).unwrap().len();
    assert_eq!(seqs(&fx.latest(10))[0], 4991);
    assert_eq!(last_scan_start_for_test(&fx.file), Some(0));

    fx.append(5001, 5100, 1100);
    assert_eq!(seqs(&fx.latest(10)), (5091..=5100).collect::<Vec<_>>());
    let scan_from = last_scan_start_for_test(&fx.file).unwrap();
    assert!(scan_from > 0);
    assert!(scan_from + 300 * 1024 >= before_len, "scan restarted at {scan_from} of {before_len}");
    let _ = fs::remove_dir_all(&fx.root);
}

#[test]
#[ignore = "timing probe, run with --ignored --nocapture"]
fn timing_for_paging_a_large_session() {
    for (count, pad) in [(2500usize, 1100usize), (20000, 2400)] {
        let fx = fixture("timing", count, true, pad);
        let size = fs::metadata(&fx.file).unwrap().len();
        let started = Instant::now();
        let latest = fx.latest(80);
        let first = started.elapsed();
        let oldest = latest.messages[0].seq;
        let started = Instant::now();
        let page = fx.before(oldest, 200);
        let one = started.elapsed();
        let started = Instant::now();
        let mut cursor = page.messages[0].seq;
        let mut turns = 0;
        while cursor > 200 && turns < 20 {
            cursor = fx.before(cursor, 200).messages[0].seq;
            turns += 1;
        }
        let rest = started.elapsed();
        eprintln!(
            "timing messages={count} bytes={size} first_tail_ms={} first_before_ms={} avg_next_before_ms={}",
            first.as_millis(),
            one.as_millis(),
            rest.as_millis() / turns.max(1)
        );
        let _ = fs::remove_dir_all(&fx.root);
    }
}

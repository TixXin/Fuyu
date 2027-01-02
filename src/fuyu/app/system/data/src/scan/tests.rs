use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use app_system_base::{
    blob::Blobs,
    flow::{Flow, Heard, begin},
    oneshot,
    path::to_slash,
    place::Places,
    test_dir::TestDir,
    trace::{Trace, Tracer},
};
use fuyu_system_base::{Out, Parts};
use fuyu_system_data::scan::{
    Grown, HEAD_OF_LONG, Lines, LinesPage, MAX_LINE, MAX_TAILS, Restart, Rule, Scan as Contract,
    Tail, Tree, TreePage,
};
use serde::{Serialize, de::DeserializeOwned};

use super::*;

const OWNER: &str = "@a/first";

struct Setup {
    dir: TestDir,
    scan: Scan,
    blobs: Blobs,
    traced: Arc<Mutex<Vec<Trace>>>,
}

fn setup(name: &str) -> Setup {
    let dir = TestDir::new(name);
    let traced: Arc<Mutex<Vec<Trace>>> = Arc::default();
    let tracer: Tracer = {
        let traced = Arc::clone(&traced);
        Arc::new(move |trace| traced.lock().unwrap().push(trace))
    };
    let data = dir.join("data");
    let places = Places::new(Arc::new(move |owner: &str| data.join(owner)), tracer);
    let blobs = Blobs::new(dir.join("spill"), places.clone());
    let scan = Scan::new(places, blobs.clone());
    Setup {
        dir,
        scan,
        blobs,
        traced,
    }
}

fn outside(setup: &Setup, name: &str, content: &[u8]) -> String {
    let path = setup.dir.join(name);
    fs::write(&path, content).expect("write");
    to_slash(&path)
}

fn append(path: &str, content: &[u8]) {
    let mut file = OpenOptions::new().append(true).open(path).expect("open");
    file.write_all(content).expect("append");
}

struct Following {
    flow: Flow,
    heard: Heard,
    seen: Vec<Grown>,
}

fn follow(setup: &Setup, path: &str, back: u64) -> Following {
    let heard = Heard::default();
    let request = Tail::new().with_path(path.to_owned()).with_back(back);
    let before = setup.scan.tails().len();
    let mut flow = setup.scan.tail(OWNER, request, heard.out());
    let began = Instant::now();
    loop {
        assert!(begin(&mut flow).is_pending(), "the tail ended");
        if setup.scan.tails().len() > before && ready(&setup.scan) {
            break;
        }
        assert!(began.elapsed() < Duration::from_secs(10), "not opened");
        std::thread::sleep(Duration::from_millis(5));
    }
    Following {
        flow,
        heard,
        seen: Vec::new(),
    }
}

fn ready(scan: &Scan) -> bool {
    let tails = scan.tails();
    tails
        .values()
        .all(|(_, held)| held.lock().unwrap().is_some())
}

impl Following {
    fn until(&mut self, done: impl Fn(&[Grown]) -> bool) -> Vec<Grown> {
        let began = Instant::now();
        loop {
            assert!(begin(&mut self.flow).is_pending(), "the tail ended");
            for value in self.heard.take() {
                self.seen
                    .push(serde_json::from_value(value).expect("grown"));
            }
            if done(&self.seen) {
                return std::mem::take(&mut self.seen);
            }
            assert!(began.elapsed() < Duration::from_secs(10), "{:?}", self.seen);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn lines(&mut self, count: usize) -> Vec<String> {
        let told = self.until(|seen| texts(seen).len() >= count);
        texts(&told)
    }
}

fn texts(told: &[Grown]) -> Vec<String> {
    let lines = told.iter().flat_map(|grown| &grown.lines);
    lines.map(|line| line.text.clone()).collect()
}

#[test]
fn only_whole_new_lines_come_and_a_cut_or_swapped_file_starts_over() {
    let setup = setup("scan-tail");
    let path = outside(&setup, "log.txt", b"old\nhalf");
    let mut tail = follow(&setup, &path, 0);
    append(&path, b" done\r\nnext\nrest");
    let told = tail.until(|seen| texts(seen).len() >= 2);
    assert_eq!(texts(&told), ["half done", "next"]);
    assert_eq!(
        told.last().unwrap().offset,
        "old\nhalf done\r\nnext\n".len() as u64
    );
    assert!(told.iter().all(|grown| grown.restarted.is_none()));
    append(&path, b"\n");
    assert_eq!(tail.lines(1), ["rest"]);
    fs::write(&path, b"short\n").expect("cut");
    let told = tail.until(|seen| !texts(seen).is_empty());
    assert_eq!(told[0].restarted, Some(Restart::Truncated));
    assert_eq!(texts(&told), ["short"]);
    let other = outside(&setup, "other", b"a different and longer file\n");
    fs::rename(&other, &path).expect("swap");
    let told = tail.until(|seen| !texts(seen).is_empty());
    assert_eq!(told[0].restarted, Some(Restart::Replaced));
    assert_eq!(texts(&told), ["a different and longer file"]);
    fs::remove_file(&path).expect("remove");
    tail.until(|seen| seen.iter().any(|grown| grown.gone));
    fs::write(&path, b"back\n").expect("again");
    let told = tail.until(|seen| !texts(seen).is_empty());
    assert_eq!(told[0].restarted, Some(Restart::Replaced));
    assert!(!told[0].gone);
    assert_eq!(setup.traced.lock().unwrap().len(), 1);
}

#[test]
fn the_end_can_be_read_again_and_a_long_line_becomes_a_blob() {
    let setup = setup("scan-back");
    let path = outside(&setup, "log.txt", b"first\nsecond\nthird\n");
    let mut tail = follow(&setup, &path, 9);
    assert_eq!(tail.lines(1), ["third"]);
    let long = "长".repeat(MAX_LINE);
    append(&path, format!("{long}\nafter\n").as_bytes());
    let told = tail.until(|seen| texts(seen).len() >= 2);
    let line = &told[0].lines[0];
    assert_eq!(line.bytes, long.len() as u64);
    assert!(line.text.len() <= HEAD_OF_LONG && long.starts_with(&line.text));
    let blob = line.blob.expect("kept");
    assert_eq!(
        setup.blobs.bytes(OWNER, blob).unwrap().as_slice(),
        long.as_bytes()
    );
    assert_eq!(texts(&told)[1], "after");
}

#[test]
fn a_plugin_follows_a_limited_number_and_loses_them_when_it_is_turned_off() {
    let setup = setup("scan-release");
    let path = outside(&setup, "log.txt", b"");
    let mut first = follow(&setup, &path, 0);
    let others: Vec<Following> = (1..MAX_TAILS).map(|_| follow(&setup, &path, 0)).collect();
    let mut refused = setup.scan.tail(
        OWNER,
        Tail::new().with_path(path.clone()).with_back(0),
        Heard::default().out(),
    );
    let std::task::Poll::Ready(Err(failure)) = begin(&mut refused) else {
        panic!("not refused");
    };
    assert_eq!(failure.code, "busy");
    drop(others);
    assert_eq!(setup.scan.tails().len(), 1);
    setup.scan.release(OWNER);
    assert!(setup.scan.tails().is_empty());
    append(&path, b"nobody hears\n");
    std::thread::sleep(Duration::from_millis(600));
    assert!(begin(&mut first.flow).is_pending());
    assert!(first.heard.take().is_empty());
    let missing = Tail::new().with_path(to_slash(&setup.dir.join("missing"))).with_back(0);
    let failed = oneshot::wait(setup.scan.tail(OWNER, missing, Heard::default().out()));
    assert_eq!(
        failed.err().map(|failure| failure.code),
        Some("not-found".into())
    );
}

fn collected<T: Serialize + DeserializeOwned + Send + 'static>() -> (Out<T>, Arc<Mutex<Vec<T>>>) {
    let got: Arc<Mutex<Vec<T>>> = Arc::default();
    let kept = Arc::clone(&got);
    let out = Out::new(Parts::new(Arc::new(move |body: Vec<u8>| {
        kept.lock()
            .unwrap()
            .push(serde_json::from_slice(&body).expect("a page"));
    })));
    (out, got)
}

fn tree(setup: &Setup, request: Tree) -> Vec<TreePage> {
    let (out, got) = collected::<TreePage>();
    let service = ScanService(setup.scan.clone());
    let caller = fuyu_system_base::Caller::of(&Arc::from(OWNER));
    oneshot::wait(service.tree(caller, request, out)).expect("listed");
    std::mem::take(&mut got.lock().unwrap())
}

#[test]
fn a_tree_is_listed_with_patterns_depth_and_time() {
    let setup = setup("scan-tree");
    let root = setup.dir.join("tree");
    for name in [
        "a/b/deep.jsonl",
        "a/one.jsonl",
        "a/note.md",
        "skip/no.jsonl",
        "top.jsonl",
    ] {
        let path = root.join(Path::new(name));
        fs::create_dir_all(path.parent().unwrap()).expect("folders");
        fs::write(path, "12345").expect("write");
    }
    let request = Tree::new()
        .with_path(to_slash(&root))
        .with_include(vec!["*.jsonl".into()])
        .with_exclude(vec!["skip".into()]);
    let paths = |pages: &[TreePage]| -> Vec<String> {
        let entries = pages.iter().flat_map(|page| &page.entries);
        entries.map(|entry| entry.path.clone()).collect()
    };
    let pages = tree(&setup, request.clone());
    assert_eq!(
        paths(&pages),
        ["top.jsonl", "a/one.jsonl", "a/b/deep.jsonl"]
    );
    assert_eq!(pages[0].entries[0].size, 5);
    assert!(pages[0].entries[0].modified_ms > 0);
    let shallow = request.clone().with_max_depth(1).with_include(Vec::new()).with_folders(true);
    assert_eq!(paths(&tree(&setup, shallow)), ["a", "top.jsonl"]);
    let later = request.with_modified_since_ms(u64::MAX);
    let pages = tree(&setup, later);
    assert_eq!(pages.len(), 1);
    assert!(pages[0].entries.is_empty());
}

#[test]
fn lines_near_the_beginning_are_found_by_rule() {
    let setup = setup("scan-lines");
    let content = "\u{feff}{\"type\":\"meta\"}\n{\"type\":\"title\",\"title\":\"标题\"}\nnoise title\n\nlast title";
    let one = outside(&setup, "one.jsonl", content.as_bytes());
    let request = Lines::new()
        .with_files(vec![one, to_slash(&setup.dir.join("missing"))])
        .with_rules(vec![
            Rule::new().with_contains(vec!["\"type\":\"title\"".into()]).with_within(0),
            Rule::new().with_contains(vec!["title".into()]).with_within(12),
        ]);
    let found = |request: Lines| -> Vec<LinesPage> {
        let (out, got) = collected::<LinesPage>();
        let service = ScanService(setup.scan.clone());
        let caller = fuyu_system_base::Caller::of(&Arc::from(OWNER));
        oneshot::wait(service.lines(caller, request, out)).expect("searched");
        std::mem::take(&mut got.lock().unwrap())
    };
    let pages = found(request.clone());
    let hits: Vec<(u32, u64, &str)> = pages[0]
        .found
        .iter()
        .map(|found| (found.rule, found.number, found.line.text.as_str()))
        .collect();
    assert_eq!(
        hits,
        [
            (0, 2, "{\"type\":\"title\",\"title\":\"标题\"}"),
            (1, 3, "noise title"),
            (1, 5, "last title"),
        ]
    );
    assert_eq!(pages[0].unread.len(), 1);
    assert_eq!(
        (pages[0].unread[0].file, pages[0].unread[0].code.as_str()),
        (1, "not-found")
    );
    let first = found(request.clone().with_rules(Vec::new()).with_per_file(1));
    assert_eq!(first[0].found[0].line.text, "{\"type\":\"meta\"}");
    assert_eq!(first[0].found.len(), 1);
    let near = found(request.with_head_bytes(10));
    assert!(near[0].found.is_empty());
}

#[test]
fn a_match_past_eight_mebibytes_uses_the_actual_line_end() {
    let setup = setup("scan-unbroken");
    let mut bytes = vec![b'X'; 9 * 1024 * 1024];
    bytes.extend_from_slice(b"tail\r\nlater");
    let file = outside(&setup, "large", &bytes);
    let request = Lines::new().with_files(vec![file]).with_head_bytes(1);
    let mut hits = Vec::new();
    setup
        .scan
        .find(OWNER, &request, &AtomicBool::new(false), |page| {
            hits.extend(page.found);
            Ok(())
        })
        .unwrap();
    assert_eq!(hits.len(), 1);
    let line = &hits[0].line;
    let length = (bytes.len() - b"\r\nlater".len()) as u64;
    assert_eq!(line.bytes, length);
    let id = line.blob.unwrap();
    assert_eq!(setup.blobs.size(OWNER, id).unwrap(), length);
    assert_eq!(
        setup.blobs.read(OWNER, id, length - 4, None).unwrap(),
        b"tail"
    );
}

#[test]
fn lines_stops_on_send_failure_or_timeout_instead_of_marking_files_unread() {
    let setup = setup("scan-lines-fatal");
    let many: String = (0..120).map(|i| format!("line {i}\n")).collect();
    let first = outside(&setup, "first.txt", many.as_bytes());
    let second = outside(&setup, "second.txt", b"second\n");
    let request = Lines::new().with_files(vec![first.clone(), second]);
    let single = Lines::new().with_files(vec![first]);

    let mut calls = 0;
    let err = setup
        .scan
        .find(OWNER, &request, &AtomicBool::new(false), |_| {
            calls += 1;
            Err(Error::failed("receiver gone"))
        })
        .unwrap_err();
    assert_eq!(err.code, app_system_base::Code::Failed);
    assert_eq!(calls, 1);

    let mut delivered = Vec::new();
    let err = setup
        .scan
        .find_within(
            OWNER,
            &single,
            &AtomicBool::new(false),
            Duration::from_millis(1_500),
            |page| {
                delivered.push(page);
                std::thread::sleep(Duration::from_millis(1_600));
                Ok(())
            },
        )
        .unwrap_err();
    assert_eq!(err.code, app_system_base::Code::Timeout);
    assert_eq!(delivered.len(), 1);
    assert!(delivered[0].unread.is_empty());
}

#[test]
fn lines_strips_bom_and_aligns_utf8_boundary_for_within_rules() {
    let setup = setup("scan-lines-bom-utf8");
    let file = outside(&setup, "bom.txt", "\u{feff}标题详情\n另一行\n".as_bytes());
    for within in [6, 5] {
        let request = Lines::new()
            .with_files(vec![file.clone()])
            .with_rules(vec![
                Rule::new()
                    .with_contains(vec!["标题".into()])
                    .with_within(within),
            ]);
        let mut hits = Vec::new();
        setup
            .scan
            .find(OWNER, &request, &AtomicBool::new(false), |page| {
                hits.extend(page.found);
                Ok(())
            })
            .unwrap();
        assert_eq!(hits.len(), 1, "within={within}");
        assert_eq!(hits[0].number, 1);
        assert_eq!(hits[0].line.text, "标题详情");
    }
}

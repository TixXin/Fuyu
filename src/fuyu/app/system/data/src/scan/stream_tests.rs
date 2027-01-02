use std::{collections::BTreeMap, fs, sync::atomic::AtomicBool};

use app_system_base::{
    blob::Blobs, path::to_slash, place::Places, test_dir::TestDir, trace::silent,
};
use fuyu_system_data::scan::{StreamLines, StreamLinesPage};
use ruzstd::encoding::{CompressionLevel, compress_to_vec};

use super::*;

fn scan(dir: &TestDir) -> Scan {
    let data = dir.join("data");
    let places = Places::new(Arc::new(move |owner: &str| data.join(owner)), silent());
    let blobs = Blobs::new(dir.join("spill"), places.clone());
    Scan::new(places, blobs)
}

fn ask(scan: &Scan, request: &StreamLines) -> (Vec<String>, StreamLinesPage) {
    let mut pages = Vec::new();
    scan.stream("@a/first", request, &AtomicBool::new(false), |page| {
        pages.push(page);
        Ok(())
    })
    .expect("streamed");
    let texts = pages
        .iter()
        .flat_map(|page| &page.found)
        .map(|found| found.line.text.clone())
        .collect();
    (texts, pages.pop().expect("a last page"))
}

#[test]
fn a_file_goes_on_from_where_it_stopped_and_starts_again_when_it_shrinks() {
    let dir = TestDir::new("stream-resume");
    let file = dir.join("log");
    fs::write(&file, b"one\ntwo\nthr").expect("write");
    let written = to_slash(&file);
    let scan = scan(&dir);
    let request = StreamLines::new().with_files(vec![written.clone()]);

    let (texts, last) = ask(&scan, &request);
    assert_eq!(texts, ["one", "two"]);
    assert_eq!(last.offsets[&written], 8);

    fs::write(&file, b"one\ntwo\nthree\n").expect("write");
    let request = request.with_offsets(last.offsets);
    let (texts, last) = ask(&scan, &request);
    assert_eq!(texts, ["three"]);
    assert!(last.restarted.is_empty());

    fs::write(&file, b"new\n").expect("write");
    let (texts, last) = ask(&scan, &request.with_offsets(last.offsets));
    assert_eq!(texts, ["new"]);
    assert_eq!(last.restarted, [0]);
}

#[test]
fn every_frame_of_a_compressed_file_is_read() {
    let dir = TestDir::new("stream-zstd");
    let file = dir.join("log.zst");
    let frame = |text: &str| compress_to_vec(text.as_bytes(), CompressionLevel::Fastest);
    let skippable = [0x50, 0x2A, 0x4D, 0x18, 2, 0, 0, 0, 9, 9];
    let bytes = [frame("one\n"), skippable.to_vec(), frame("two\n")].concat();
    fs::write(&file, bytes).expect("write");
    let written = to_slash(&file);
    let scan = scan(&dir);
    let request = StreamLines::new()
        .with_files(vec![written.clone()])
        .with_zstd(true)
        .with_per_file(1);

    let (texts, last) = ask(&scan, &request);
    assert_eq!(texts, ["one"]);
    assert_eq!(last.offsets, BTreeMap::from([(written.clone(), 4)]));

    let (texts, last) = ask(&scan, &request.with_offsets(last.offsets));
    assert_eq!(texts, ["two"]);
    assert_eq!(last.offsets[&written], 8);
}

#[test]
fn stream_stops_on_send_failure_instead_of_marking_file_unread() {
    let dir = TestDir::new("stream-send-fatal");
    let many: String = (0..120).map(|i| format!("line {i}\n")).collect();
    let first = dir.join("first.log");
    let second = dir.join("second.log");
    fs::write(&first, many.as_bytes()).expect("write first");
    fs::write(&second, b"second\n").expect("write second");
    let scan = scan(&dir);
    let request = StreamLines::new().with_files(vec![to_slash(&first), to_slash(&second)]);

    let mut calls = 0;
    let err = scan
        .stream("@a/first", &request, &AtomicBool::new(false), |_| {
            calls += 1;
            Err(Error::failed("receiver gone"))
        })
        .unwrap_err();
    assert_eq!(err.code, app_system_base::Code::Failed);
    assert_eq!(calls, 1);
}

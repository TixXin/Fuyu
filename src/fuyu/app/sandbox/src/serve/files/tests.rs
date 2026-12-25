use std::collections::BTreeSet;

use super::*;

fn listed(folder: &mut Folder, room: usize) -> Vec<String> {
    let (mut names, mut cookie) = (Vec::new(), 0);
    loop {
        let mut bytes = vec![0; room];
        let used = folder.fill(cookie, &mut bytes).unwrap();
        let mut left = &bytes[..used];
        while left.len() >= 24 {
            let length = u32::from_le_bytes(left[16..20].try_into().unwrap()) as usize;
            let Some(name) = left.get(24..24 + length) else {
                break;
            };
            names.push(String::from_utf8(name.to_vec()).unwrap());
            cookie = u64::from_le_bytes(left[..8].try_into().unwrap());
            left = &left[24 + length..];
        }
        if used < room {
            return names;
        }
    }
}

#[test]
fn a_large_folder_is_read_in_pieces_and_nothing_is_missed() {
    let folder = tempfile::tempdir().unwrap();
    for number in 0..500 {
        std::fs::write(folder.path().join(format!("file-{number}")), "").unwrap();
    }
    let Ok(Handle::Dir(mut open)) = Folder::at(folder.path()) else {
        panic!("not opened")
    };
    for room in [40, 100, 4096, 1 << 20] {
        let names = listed(&mut open, room);
        assert_eq!(names.len(), 502, "{room}");
        assert_eq!(names[..2], [".", ".."]);
        assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), 502);
        assert!(open.back.len() <= 1 && open.left.is_none());
    }
}

#[test]
fn a_folder_opened_to_be_read_is_a_folder_and_a_file_is_a_file() {
    let folder = tempfile::tempdir().unwrap();
    let fence = Fence::new(folder.path());
    let (inner, file) = (fence.data().join("inner"), fence.data().join("file"));
    std::fs::create_dir(&inner).unwrap();
    std::fs::write(&file, "x").unwrap();
    let ask = Opening {
        dir: 3,
        path: String::new(),
        follow: true,
        flags: 0,
        rights: RIGHT_READ,
        fd_flags: 0,
        out: 0,
    };
    let opened = open_either(&ask, &inner, &fence);
    assert!(matches!(opened, Ok(Handle::Dir(_))));
    let opened = open_either(&ask, &file, &fence);
    assert!(matches!(opened, Ok(Handle::File { .. })));
}

fn run_wat(folder: &Path, code: &str, tape: Option<&Path>) -> Vec<u8> {
    use super::super::{
        machine::{Load, Machine},
        seat::Seat,
        tape::Tape,
    };

    let wasm = folder.join("plugin.wat");
    std::fs::write(&wasm, code).unwrap();
    let load = Load {
        code: wasm,
        data: folder.join("data"),
        memory_mb: 8,
        tape: tape.map(Path::to_path_buf),
    };
    let record = tape
        .map(|path| Tape::record(path, &load).unwrap())
        .unwrap_or_default();
    let (up, _rx) = std::sync::mpsc::channel();
    let seat = Arc::new(Seat::new(up, 1));
    let mut machine = Machine::new(&load, &seat, record).unwrap();
    machine.begin().unwrap();
    machine.turn(1, b"[]").unwrap().concat()
}

#[test]
fn opening_a_folder_without_the_directory_flag_recognizes_it_and_refuses_writes() {
    let folder = tempfile::tempdir().unwrap();
    let sub = folder.path().join("data").join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("a.txt"), "ok").unwrap();
    let code = r#"(module
      (import "wasi_snapshot_preview1" "path_open"
        (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
      (import "wasi_snapshot_preview1" "fd_fdstat_get"
        (func $stat (param i32 i32) (result i32)))
      (import "wasi_snapshot_preview1" "fd_readdir"
        (func $readdir (param i32 i32 i32 i64 i32) (result i32)))
      (memory (export "memory") 2)
      (data (i32.const 16) "sub")
      (data (i32.const 24) "a.txt")
      (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
      (func (export "fuyu_turn") (param i32) (result i64)
        (i32.store8 (i32.const 500) (call $open (i32.const 3) (i32.const 1)
          (i32.const 16) (i32.const 3) (i32.const 0) (i64.const 2) (i64.const 0)
          (i32.const 0) (i32.const 32)))
        (drop (call $stat (i32.load (i32.const 32)) (i32.const 64)))
        (i32.store8 (i32.const 501) (i32.load8_u (i32.const 64)))
        (i32.store8 (i32.const 502) (call $readdir (i32.load (i32.const 32))
          (i32.const 256) (i32.const 256) (i64.const 0) (i32.const 96)))
        (i32.store8 (i32.const 503) (call $open (i32.load (i32.const 32)) (i32.const 1)
          (i32.const 24) (i32.const 5) (i32.const 0) (i64.const 2) (i64.const 0)
          (i32.const 0) (i32.const 40)))
        (i32.store8 (i32.const 504) (call $open (i32.const 3) (i32.const 1)
          (i32.const 16) (i32.const 3) (i32.const 9) (i64.const 64) (i64.const 0)
          (i32.const 0) (i32.const 44)))
        (i64.or (i64.shl (i64.const 500) (i64.const 32)) (i64.const 5))))"#;
    assert_eq!(run_wat(folder.path(), code, None), [0, 3, 0, 0, 31]);
}

#[test]
fn renaming_a_file_in_a_recorded_run_replays_cleanly() {
    let folder = tempfile::tempdir().unwrap();
    let data = folder.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("from.txt"), "hello").unwrap();
    let tape = folder.path().join("rename.run");
    let code = r#"(module
      (import "wasi_snapshot_preview1" "path_rename"
        (func $rename (param i32 i32 i32 i32 i32 i32) (result i32)))
      (import "wasi_snapshot_preview1" "clock_time_get"
        (func $clock (param i32 i64 i32) (result i32)))
      (memory (export "memory") 2)
      (data (i32.const 16) "from.txt")
      (data (i32.const 32) "to.txt")
      (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
      (func (export "fuyu_turn") (param i32) (result i64)
        (i32.store8 (i32.const 500) (call $rename (i32.const 3) (i32.const 16) (i32.const 8)
          (i32.const 3) (i32.const 32) (i32.const 6)))
        (drop (call $clock (i32.const 1) (i64.const 0) (i32.const 64)))
        (i32.store (i32.const 501) (i32.load (i32.const 64)))
        (i64.or (i64.shl (i64.const 500) (i64.const 32)) (i64.const 5))))"#;
    let live = run_wat(folder.path(), code, Some(&tape));
    assert_eq!(live[0], 0);
    assert!(data.join("to.txt").is_file());
    let replayed = crate::replay(&tape).unwrap();
    assert_eq!(replayed.turns.len(), 1);
    assert_eq!(replayed.turns[0].1, live);
}

#[test]
fn invalid_seeks_bad_clocks_and_out_of_bounds_readdir_are_rejected() {
    let folder = tempfile::tempdir().unwrap();
    let data = folder.path().join("data");
    std::fs::create_dir_all(data.join("empty")).unwrap();
    std::fs::write(data.join("f.txt"), "hello").unwrap();
    let code = r#"(module
      (import "wasi_snapshot_preview1" "path_open"
        (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
      (import "wasi_snapshot_preview1" "fd_seek"
        (func $seek (param i32 i64 i32 i32) (result i32)))
      (import "wasi_snapshot_preview1" "fd_readdir"
        (func $readdir (param i32 i32 i32 i64 i32) (result i32)))
      (import "wasi_snapshot_preview1" "clock_res_get"
        (func $res (param i32 i32) (result i32)))
      (import "wasi_snapshot_preview1" "poll_oneoff"
        (func $poll (param i32 i32 i32 i32) (result i32)))
      (memory (export "memory") 2)
      (data (i32.const 16) "f.txt")
      (data (i32.const 24) "empty")
      (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
      (func (export "fuyu_turn") (param i32) (result i64)
        (drop (call $open (i32.const 3) (i32.const 1) (i32.const 16) (i32.const 5)
          (i32.const 0) (i64.const 2) (i64.const 0) (i32.const 0) (i32.const 32)))
        (drop (call $open (i32.const 3) (i32.const 1) (i32.const 24) (i32.const 5)
          (i32.const 2) (i64.const 2) (i64.const 0) (i32.const 0) (i32.const 36)))
        (i32.store8 (i32.const 500) (call $seek (i32.load (i32.const 32))
          (i64.const -1) (i32.const 0) (i32.const 80)))
        (i32.store8 (i32.const 501) (call $seek (i32.load (i32.const 32))
          (i64.const -10) (i32.const 1) (i32.const 80)))
        (i32.store8 (i32.const 502) (call $readdir (i32.load (i32.const 36))
          (i32.const 131010) (i32.const 4096) (i64.const 0) (i32.const 88)))
        (i32.store8 (i32.const 503) (call $res (i32.const 99) (i32.const 80)))
        (i32.store (i32.const 144) (i32.const 99))
        (i32.store8 (i32.const 504) (call $poll (i32.const 128) (i32.const 200)
          (i32.const 1) (i32.const 240)))
        (i64.or (i64.shl (i64.const 500) (i64.const 32)) (i64.const 5))))"#;
    assert_eq!(run_wat(folder.path(), code, None), [28, 28, 21, 28, 28]);
}

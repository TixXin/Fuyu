pub const ECHO: &str = r#"(module
  (memory (export "memory") 2)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param $length i32) (result i64)
    (i64.or (i64.shl (i64.extend_i32_u (i32.const 1024)) (i64.const 32)) (i64.extend_i32_u (local.get $length)))))"#;

pub const COUNT: &str = r#"(module
  (memory (export "memory") 2)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (data (i32.const 16) "[0]")
  (func (export "fuyu_turn") (param $length i32) (result i64)
    (i32.store8 (i32.const 17) (i32.add (i32.load8_u (i32.const 17)) (i32.const 1)))
    (i64.or (i64.shl (i64.extend_i32_u (i32.const 16)) (i64.const 32)) (i64.extend_i32_u (i32.const 3)))))"#;

pub const TRAP: &str = r#"(module
  (memory (export "memory") 2)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param $length i32) (result i64)
    unreachable))"#;

pub const SPIN: &str = r#"(module
  (memory (export "memory") 2)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param $length i32) (result i64)
    (loop $again (br $again)) (i64.const 0)))"#;

pub const GROW: &str = r#"(module
  (memory (export "memory") 2)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param $length i32) (result i64)
    (loop $again (drop (memory.grow (i32.const 1))) (br $again)) (i64.const 0)))"#;

pub const DEEP: &str = r#"(module
  (memory (export "memory") 2)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func $deep (call $deep) (call $deep))
  (func (export "fuyu_turn") (param $length i32) (result i64)
    (call $deep) (i64.const 0)))"#;

pub const OUTSIDE: &str = r#"(module
  (memory (export "memory") 2)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param $length i32) (result i64)
    (i64.or (i64.shl (i64.extend_i32_u (i32.const 131000)) (i64.const 32)) (i64.extend_i32_u (i32.const 5000)))))"#;

pub const BAD_BUFFER: &str = r#"(module
  (memory (export "memory") 2)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const -16))
  (func (export "fuyu_turn") (param $length i32) (result i64)
    (i64.const 0)))"#;

pub const NOT_JSON_AND_LARGE: &str = r#"(module
  (memory (export "memory") 80)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param $length i32) (result i64)
    (memory.fill (i32.const 2048) (i32.const 120) (i32.const 4300000))
    (i64.or (i64.shl (i64.extend_i32_u (i32.const 2048)) (i64.const 32)) (i64.extend_i32_u (i32.const 4300000)))))"#;

pub const ONE_LARGE: &str = r#"(module
  (memory (export "memory") 80)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param $length i32) (result i64)
    (memory.fill (i32.const 2048) (i32.const 120) (i32.const 4300000))
    (i32.store8 (i32.const 2048) (i32.const 91))
    (i32.store8 (i32.const 2049) (i32.const 34))
    (i32.store8 (i32.const 4302046) (i32.const 34))
    (i32.store8 (i32.const 4302047) (i32.const 93))
    (i64.or (i64.shl (i64.extend_i32_u (i32.const 2048)) (i64.const 32)) (i64.extend_i32_u (i32.const 4300000)))))"#;

pub const MANY_LARGE: &str = r#"(module
  (memory (export "memory") 120)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param $length i32) (result i64)
    (memory.fill (i32.const 2048) (i32.const 120) (i32.const 6000001))
    (i32.store8 (i32.const 2048) (i32.const 91))
    (i32.store8 (i32.const 2049) (i32.const 34)) (i32.store8 (i32.const 1002047) (i32.const 34)) (i32.store8 (i32.const 1002048) (i32.const 44))
    (i32.store8 (i32.const 1002049) (i32.const 34)) (i32.store8 (i32.const 2002047) (i32.const 34)) (i32.store8 (i32.const 2002048) (i32.const 44))
    (i32.store8 (i32.const 2002049) (i32.const 34)) (i32.store8 (i32.const 3002047) (i32.const 34)) (i32.store8 (i32.const 3002048) (i32.const 44))
    (i32.store8 (i32.const 3002049) (i32.const 34)) (i32.store8 (i32.const 4002047) (i32.const 34)) (i32.store8 (i32.const 4002048) (i32.const 44))
    (i32.store8 (i32.const 4002049) (i32.const 34)) (i32.store8 (i32.const 5002047) (i32.const 34)) (i32.store8 (i32.const 5002048) (i32.const 44))
    (i32.store8 (i32.const 5002049) (i32.const 34)) (i32.store8 (i32.const 6002047) (i32.const 34)) (i32.store8 (i32.const 6002048) (i32.const 93))
    (i64.or (i64.shl (i64.extend_i32_u (i32.const 2048)) (i64.const 32)) (i64.extend_i32_u (i32.const 6000001)))))"#;

pub const BUSY: &str = r#"(module
  (memory (export "memory") 2)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (data (i32.const 16) "[]")
  (func (export "fuyu_turn") (param $length i32) (result i64)
    (local $left i64)
    (local.set $left (i64.const 300000000))
    (loop $again
      (local.set $left (i64.sub (local.get $left) (i64.const 1)))
      (br_if $again (i64.ne (local.get $left) (i64.const 0))))
    (i64.or (i64.shl (i64.extend_i32_u (i32.const 16)) (i64.const 32)) (i64.extend_i32_u (i32.const 2)))))"#;

pub const PRINT_A_LOT: &str = r#"(module
  (import "wasi_snapshot_preview1" "fd_write" (func $write (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 2)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (data (i32.const 16) "[]")
  (data (i32.const 32) "hello\n")
  (func (export "fuyu_turn") (param $length i32) (result i64)
    (local $left i32)
    (i32.store (i32.const 64) (i32.const 32))
    (i32.store (i32.const 68) (i32.const 6))
    (local.set $left (i32.const 5000))
    (loop $again
      (drop (call $write (i32.const 1) (i32.const 64) (i32.const 1) (i32.const 72)))
      (local.set $left (i32.sub (local.get $left) (i32.const 1)))
      (br_if $again (local.get $left)))
    (i64.or (i64.shl (i64.extend_i32_u (i32.const 16)) (i64.const 32)) (i64.extend_i32_u (i32.const 2)))))"#;

pub const ODD_IMPORT: &str = r#"(module
  (import "env" "launch_rockets" (func $odd))
  (memory (export "memory") 2)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param $length i32) (result i64)
    (call $odd) (i64.const 0)))"#;

pub fn reads(path: &str) -> String {
    format!(
        r#"(module
  (import "wasi_snapshot_preview1" "path_open"
    (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
  (memory (export "memory") 2)
  (data (i32.const 16) "[0]")
  (data (i32.const 64) "{path}")
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param i32) (result i64)
    (i32.store8 (i32.const 17) (i32.add (i32.const 48)
      (call $open (i32.const 3) (i32.const 1) (i32.const 64) (i32.const {length})
        (i32.const 0) (i64.const 2) (i64.const 0) (i32.const 0) (i32.const 32))))
    (i64.or (i64.shl (i64.const 16) (i64.const 32)) (i64.const 3))))"#,
        length = path.len()
    )
}

pub const LEAKY: &str = r#"(module
  (import "wasi_snapshot_preview1" "path_open"
    (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_read"
    (func $read (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 2)
  (data (i32.const 64) "secret.txt")
  (data (i32.const 48) "\00\08\00\00\40\00\00\00")
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 4096))
  (func (export "fuyu_turn") (param i32) (result i64)
    (if (call $open (i32.const 3) (i32.const 1) (i32.const 64) (i32.const 10)
        (i32.const 0) (i64.const 2) (i64.const 0) (i32.const 0) (i32.const 32))
      (then (return (i64.or (i64.shl (i64.const 64) (i64.const 32)) (i64.const 1)))))
    (drop (call $read (i32.load (i32.const 32)) (i32.const 48) (i32.const 1) (i32.const 40)))
    unreachable))"#;

pub const MOODY: &str = r#"(module
  (import "wasi_snapshot_preview1" "random_get" (func $random (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "clock_time_get"
    (func $time (param i32 i64 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_write"
    (func $write (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 2)
  (global $turns (mut i32) (i32.const 0))
  (data (i32.const 32) "hello\0a")
  (data (i32.const 48) "\20\00\00\00\06\00\00\00")
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func $digit (param $at i32)
    (i32.store8 (local.get $at)
      (i32.add (i32.const 65) (i32.and (i32.load8_u (local.get $at)) (i32.const 15)))))
  (func (export "fuyu_turn") (param i32) (result i64)
    (local $at i32)
    (global.set $turns (i32.add (global.get $turns) (i32.const 1)))
    (drop (call $write (i32.const 1) (i32.const 48) (i32.const 1) (i32.const 56)))
    (if (i32.eq (global.get $turns) (i32.const 3)) (then unreachable))
    (drop (call $random (i32.const 100) (i32.const 16)))
    (drop (call $time (i32.const 1) (i64.const 0) (i32.const 116)))
    (local.set $at (i32.const 100))
    (loop $all
      (call $digit (local.get $at))
      (local.set $at (i32.add (local.get $at) (i32.const 1)))
      (br_if $all (i32.lt_u (local.get $at) (i32.const 124))))
    (i64.or (i64.shl (i64.const 100) (i64.const 32)) (i64.const 24))))"#;

pub const OPENS_300: &str = r#"(module
  (import "wasi_snapshot_preview1" "path_open"
    (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
  (memory (export "memory") 2)
  (data (i32.const 16) "[0]")
  (data (i32.const 64) "x.txt")
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param i32) (result i64)
    (local $left i32)
    (local.set $left (i32.const 300))
    (loop $again
      (i32.store8 (i32.const 17) (i32.add (i32.const 48)
        (call $open (i32.const 3) (i32.const 1) (i32.const 64) (i32.const 5)
          (i32.const 1) (i64.const 2) (i64.const 0) (i32.const 0) (i32.const 32))))
      (local.set $left (i32.sub (local.get $left) (i32.const 1)))
      (br_if $again (local.get $left)))
    (i64.or (i64.shl (i64.const 16) (i64.const 32)) (i64.const 3))))"#;

pub const LARGE_TABLE: &str = r#"(module
  (memory (export "memory") 2)
  (table 200000 funcref)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param i32) (result i64) (i64.const 0)))"#;

pub fn pages(most: u32) -> String {
    format!(
        r#"(module
  (memory (export "memory") 2)
  (data (i32.const 16) "[1]")
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param $length i32) (result i64) (local $at i32)
    (loop $more
      (local.set $at (i32.mul (memory.size) (i32.const 65536)))
      (drop (memory.grow (i32.const 1)))
      (if (i32.load (local.get $at)) (then unreachable))
      (i32.store (local.get $at) (local.get $at))
      (br_if $more (i32.lt_u (memory.size) (i32.const {most}))))
    (loop $back
      (if (i32.ne (i32.load (local.get $at)) (local.get $at)) (then unreachable))
      (local.set $at (i32.sub (local.get $at) (i32.const 65536)))
      (br_if $back (i32.ge_u (local.get $at) (i32.const 131072))))
    (i64.or (i64.shl (i64.const 16) (i64.const 32)) (i64.const 3))))"#
    )
}

const WITH_FILES: &str = r#"
  (import "wasi_snapshot_preview1" "path_open"
    (func $path_open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_write" (func $write (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "poll_oneoff" (func $poll (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 2)
  (data (i32.const 16) "[]")
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func $open (param $at i32) (param $length i32)
    (drop (call $path_open (i32.const 3) (i32.const 1) (local.get $at) (local.get $length)
      (i32.const 0) (i64.const 2) (i64.const 0) (i32.const 0) (i32.const 32))))"#;

pub fn falls_as_it_starts(path: &str) -> String {
    format!(
        r#"(module {WITH_FILES}
  (data (i32.const 400) "{path}")
  (data (i32.const 48) "it went wrong\n")
  (func (export "_initialize")
    (call $open (i32.const 400) (i32.const {length}))
    (i32.store (i32.const 64) (i32.const 48))
    (i32.store (i32.const 68) (i32.const 14))
    (drop (call $write (i32.const 2) (i32.const 64) (i32.const 1) (i32.const 72)))
    unreachable)
  (func (export "fuyu_turn") (param i32) (result i64) (i64.const 0)))"#,
        length = path.len()
    )
}

pub fn sleeps_between(first: &str, second: &str) -> String {
    format!(
        r#"(module {WITH_FILES}
  (data (i32.const 400) "{first}")
  (data (i32.const 700) "{second}")
  (func (export "fuyu_turn") (param i32) (result i64)
    (call $open (i32.const 400) (i32.const {}))
    (i64.store (i32.const 88) (i64.const 400000000))
    (i32.store (i32.const 80) (i32.const 1))
    (drop (call $poll (i32.const 64) (i32.const 128) (i32.const 1) (i32.const 192)))
    (call $open (i32.const 700) (i32.const {}))
    (i64.or (i64.shl (i64.const 16) (i64.const 32)) (i64.const 2))))"#,
        first.len(),
        second.len()
    )
}

pub fn sleeps(begin_ms: u64, each_ms: u64, times: u32) -> String {
    format!(
        r#"(module
  (import "wasi_snapshot_preview1" "poll_oneoff" (func $poll (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 2)
  (data (i32.const 16) "[]")
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func $sleep (param $ms i64)
    (i64.store (i32.const 88) (i64.mul (local.get $ms) (i64.const 1000000)))
    (i32.store (i32.const 80) (i32.const 1))
    (drop (call $poll (i32.const 64) (i32.const 128) (i32.const 1) (i32.const 192))))
  (func (export "_initialize") (call $sleep (i64.const {begin_ms})))
  (func (export "fuyu_turn") (param i32) (result i64) (local $left i32)
    (local.set $left (i32.const {times}))
    (loop $again
      (call $sleep (i64.const {each_ms}))
      (local.set $left (i32.sub (local.get $left) (i32.const 1)))
      (br_if $again (local.get $left)))
    (i64.or (i64.shl (i64.const 16) (i64.const 32)) (i64.const 2))))"#
    )
}

pub fn opens_then(path: &str, then: &str) -> String {
    format!(
        r#"(module {WITH_FILES}
  (data (i32.const 400) "{path}")
  (func $sleep (param $ms i64)
    (i64.store (i32.const 88) (i64.mul (local.get $ms) (i64.const 1000000)))
    (i32.store (i32.const 80) (i32.const 1))
    (drop (call $poll (i32.const 64) (i32.const 128) (i32.const 1) (i32.const 192))))
  (func (export "fuyu_turn") (param i32) (result i64)
    (call $open (i32.const 400) (i32.const {}))
    {then}
    (i64.or (i64.shl (i64.const 16) (i64.const 32)) (i64.const 2))))"#,
        path.len(),
    )
}

pub const FOR_EVER: &str = "(loop $again (br $again))";
pub const FOUR_SECONDS: &str = "(call $sleep (i64.const 4000))";

pub fn takes_random(length: u32) -> String {
    format!(
        r#"(module
  (import "wasi_snapshot_preview1" "random_get" (func $random (param i32 i32) (result i32)))
  (memory (export "memory") 20)
  (data (i32.const 16) "[0]")
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param i32) (result i64)
    (i32.store8 (i32.const 17) (i32.add (i32.const 48)
      (call $random (i32.const 2048) (i32.const {length}))))
    (i64.or (i64.shl (i64.const 16) (i64.const 32)) (i64.const 3))))"#
    )
}

pub fn gives_large(count: u32, each: u32) -> String {
    let mut marks = String::from("(i32.store8 (i32.const 2048) (i32.const 91))");
    for number in 0..count {
        let first = 2049 + number * (each + 1);
        let after = if number + 1 == count { 93 } else { 44 };
        for (at, letter) in [(first, 34), (first + each - 1, 34), (first + each, after)] {
            marks += &format!("(i32.store8 (i32.const {at}) (i32.const {letter}))");
        }
    }
    let length = 1 + count * (each + 1);
    format!(
        r#"(module
  (memory (export "memory") {pages})
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param i32) (result i64)
    (memory.fill (i32.const 2048) (i32.const 120) (i32.const {length}))
    {marks}
    (i64.or (i64.shl (i64.const 2048) (i64.const 32)) (i64.const {length}))))"#,
        pages = length / 65_536 + 2
    )
}

pub const GIVES_BLANKS: &str = r#"(module
  (memory (export "memory") 8)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param i32) (result i64)
    (memory.fill (i32.const 2048) (i32.const 32) (i32.const 300000))
    (i32.store8 (i32.const 2048) (i32.const 91))
    (i32.store8 (i32.const 302047) (i32.const 93))
    (i64.or (i64.shl (i64.const 2048) (i64.const 32)) (i64.const 300000))))"#;

pub fn gives_many(count: u32) -> String {
    format!(
        r#"(module
  (memory (export "memory") 8)
  (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
  (func (export "fuyu_turn") (param i32) (result i64) (local $left i32)
    (i32.store8 (i32.const 2048) (i32.const 91))
    (local.set $left (i32.const {count}))
    (loop $again
      (local.set $left (i32.sub (local.get $left) (i32.const 1)))
      (i32.store16 (i32.add (i32.const 2049) (i32.mul (local.get $left) (i32.const 2))) (i32.const 0x2c30))
      (br_if $again (local.get $left)))
    (i32.store8 (i32.const {last}) (i32.const 93))
    (i64.or (i64.shl (i64.const 2048) (i64.const 32)) (i64.const {length}))))"#,
        last = 2048 + 2 * count,
        length = 2 * count + 1
    )
}

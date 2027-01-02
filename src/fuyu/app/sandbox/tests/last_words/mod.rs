use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn last_words_without_a_newline_and_closed_stdout_survive_and_replay() {
    let bench = Bench::new();
    let tape = bench.folder.path().join("tapes").join("tail.run");
    let code = r#"(module
      (import "wasi_snapshot_preview1" "fd_write" (func $write (param i32 i32 i32 i32) (result i32)))
      (import "wasi_snapshot_preview1" "fd_close" (func $close (param i32) (result i32)))
      (memory (export "memory") 2)
      (data (i32.const 32) "last words")
      (data (i32.const 48) "\20\00\00\00\0a\00\00\00")
      (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
      (func (export "fuyu_turn") (param i32) (result i64)
        (drop (call $write (i32.const 2) (i32.const 48) (i32.const 1) (i32.const 56)))
        (drop (call $close (i32.const 1)))
        (if (i32.ne (call $write (i32.const 1) (i32.const 48) (i32.const 1) (i32.const 56)) (i32.const 8))
          (then (return (i64.const 0))))
        unreachable))"#;
    let Ok(mut one) = bench.taped("@t/tail", code, true, Some(tape.clone())).await else { panic!("did not start") };
    one.copy.turn(1, b"[]".to_vec());
    assert_eq!(fault(&one.next().await), Some(Fault::Code));
    assert_eq!(line(&mut one).await, "stderr: last words");
    let replayed = app_sandbox::replay(&tape).unwrap();
    assert_eq!(replayed.lines, ["stderr: last words"]);
    assert!(replayed.was.is_some());
    assert_eq!(replayed.was, replayed.now);
}

#[tokio::test(flavor = "multi_thread")]
async fn random_bytes_a_multi_piece_answer_and_a_bad_wasm_all_replay() {
    let bench = Bench::new();
    let bad_tape = bench.folder.path().join("tapes").join("bad.run");
    let Ok(mut bad) = bench.taped("@t/bad", "hello", true, Some(bad_tape.clone())).await else { panic!("did not start") };
    bad.copy.turn(1, b"[]".to_vec());
    assert_eq!(fault(&bad.next().await), Some(Fault::Load));
    let bad_replay = app_sandbox::replay(&bad_tape).unwrap();
    assert!(bad_replay.was.is_some() && bad_replay.was == bad_replay.now);

    let big_tape = bench.folder.path().join("tapes").join("big.run");
    let code = r#"(module
      (import "wasi_snapshot_preview1" "random_get" (func $random (param i32 i32) (result i32)))
      (memory (export "memory") 120)
      (global $turns (mut i32) (i32.const 0))
      (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
      (func (export "fuyu_turn") (param i32) (result i64)
        (if (global.get $turns) (then unreachable))
        (global.set $turns (i32.const 1))
        (drop (call $random (i32.const 2048) (i32.const 1000000)))
        (memory.fill (i32.const 2048) (i32.const 120) (i32.const 6000001))
        (i32.store8 (i32.const 2048) (i32.const 91))
        (i32.store8 (i32.const 2049) (i32.const 34)) (i32.store8 (i32.const 1002047) (i32.const 34)) (i32.store8 (i32.const 1002048) (i32.const 44))
        (i32.store8 (i32.const 1002049) (i32.const 34)) (i32.store8 (i32.const 2002047) (i32.const 34)) (i32.store8 (i32.const 2002048) (i32.const 44))
        (i32.store8 (i32.const 2002049) (i32.const 34)) (i32.store8 (i32.const 3002047) (i32.const 34)) (i32.store8 (i32.const 3002048) (i32.const 44))
        (i32.store8 (i32.const 3002049) (i32.const 34)) (i32.store8 (i32.const 4002047) (i32.const 34)) (i32.store8 (i32.const 4002048) (i32.const 44))
        (i32.store8 (i32.const 4002049) (i32.const 34)) (i32.store8 (i32.const 5002047) (i32.const 34)) (i32.store8 (i32.const 5002048) (i32.const 44))
        (i32.store8 (i32.const 5002049) (i32.const 34)) (i32.store8 (i32.const 6002047) (i32.const 34)) (i32.store8 (i32.const 6002048) (i32.const 93))
        (i64.or (i64.shl (i64.const 2048) (i64.const 32)) (i64.const 6000001))))"#;
    let Ok(mut big) = bench.taped("@t/big", code, true, Some(big_tape.clone())).await else { panic!("did not start") };
    big.copy.turn(1, b"[]".to_vec());
    while !matches!(big.next().await, Heard::Answer(_, true)) {}
    assert_eq!(fault(&big.ask("[]").await), Some(Fault::Code));
    let replayed = app_sandbox::replay(&big_tape).unwrap();
    let items: Vec<serde_json::Value> = serde_json::from_slice(&replayed.turns[0].1).unwrap();
    assert_eq!(items.len(), 6);
    assert_eq!(replayed.was, replayed.now);
}

#[tokio::test(flavor = "multi_thread")]
async fn completed_messages_in_a_failing_batch_are_flushed_before_fault() {
    let bench = Bench::new();
    let saved = r#"[{"state":{"body":{"saved":1}}}]"#;
    let escaped = saved.replace('"', r#"\""#);
    let len = saved.len();
    let code = format!(
        r#"(module
      (memory (export "memory") 2)
      (global $calls (mut i32) (i32.const 0))
      (data (i32.const 32) "{escaped}")
      (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
      (func (export "fuyu_turn") (param i32) (result i64)
        (if (global.get $calls) (then unreachable))
        (global.set $calls (i32.const 1))
        (i64.or (i64.shl (i64.const 32) (i64.const 32)) (i64.const {len}))))"#
    );
    let mut one = bench.run("@t/partial", &code).await;
    one.copy.turn(2, b"[1,2]".to_vec());
    assert_eq!(one.next().await, Heard::Answer(saved.as_bytes().to_vec(), false));
    assert_eq!(fault(&one.next().await), Some(Fault::Code));

    let half_bad = r#"[{"state":{"body":{"leaked":2}}}, broken"#;
    let bad_escaped = half_bad.replace('"', r#"\""#);
    let bad_len = half_bad.len();
    let bad_json_code = format!(
        r#"(module
      (memory (export "memory") 2)
      (global $calls (mut i32) (i32.const 0))
      (data (i32.const 32) "{escaped}")
      (data (i32.const 256) "{bad_escaped}")
      (func (export "fuyu_buffer") (param i32) (result i32) (i32.const 1024))
      (func (export "fuyu_turn") (param i32) (result i64)
        (if (global.get $calls)
          (then (return (i64.or (i64.shl (i64.const 256) (i64.const 32)) (i64.const {bad_len})))))
        (global.set $calls (i32.const 1))
        (i64.or (i64.shl (i64.const 32) (i64.const 32)) (i64.const {len}))))"#
    );
    let mut two = bench.run("@t/partial-json", &bad_json_code).await;
    two.copy.turn(2, b"[1,2]".to_vec());
    assert_eq!(two.next().await, Heard::Answer(saved.as_bytes().to_vec(), false));
    assert_eq!(fault(&two.next().await), Some(Fault::Code));
}

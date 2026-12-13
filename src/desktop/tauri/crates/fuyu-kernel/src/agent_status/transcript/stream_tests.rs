use std::io::Cursor;

use super::{run_relay, StreamRelay, TranscriptStreamEvent};

fn relay() -> StreamRelay {
    StreamRelay::new("claudeCode", "sess-1", "sess-1-100".to_string())
}

fn start(id: &str) -> String {
    format!(
        r#"{{"type":"stream_event","event":{{"type":"message_start","message":{{"id":"{id}","type":"message","role":"assistant","content":[]}}}},"session_id":"sess-1","parent_tool_use_id":null,"uuid":"e0"}}"#
    )
}

fn delta(kind: &str, field: &str, piece: &str) -> String {
    let piece = serde_json::to_string(piece).unwrap();
    format!(
        r#"{{"type":"stream_event","event":{{"type":"content_block_delta","index":0,"delta":{{"type":"{kind}","{field}":{piece}}}}},"session_id":"sess-1","parent_tool_use_id":null,"uuid":"e1"}}"#
    )
}

fn text(piece: &str) -> String {
    delta("text_delta", "text", piece)
}

fn thinking(piece: &str) -> String {
    delta("thinking_delta", "thinking", piece)
}

const STOP: &str = r#"{"type":"stream_event","event":{"type":"content_block_stop","index":0},"session_id":"sess-1","parent_tool_use_id":null,"uuid":"e2"}"#;
const RESULT: &str = r#"{"type":"result","subtype":"success","is_error":false,"result":"Hello","session_id":"sess-1"}"#;
const FAILED: &str = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"session_id":"sess-1"}"#;

type Body = (String, Option<String>, Option<String>, Option<String>);

fn bodies(events: &[TranscriptStreamEvent]) -> Vec<Body> {
    events
        .iter()
        .map(|item| (item.phase.clone(), item.text.clone(), item.thinking.clone(), item.mode.clone()))
        .collect()
}

#[test]
fn text_deltas_arrive_as_ordered_appends_with_the_message_id() {
    let mut relay = relay();
    assert!(relay.feed_line(&start("msg_1"), 0, Some(1)).is_empty());
    let first = relay.feed_line(&text("Hel"), 10, Some(1));
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].seq, 1);
    assert_eq!(first[0].message_id.as_deref(), Some("msg_1"));
    assert_eq!(first[0].role.as_deref(), Some("assistant"));
    assert_eq!(first[0].text.as_deref(), Some("Hel"));
    assert_eq!(first[0].mode.as_deref(), Some("replace"));
    let second = relay.feed_line(&text("lo wörld"), 200, Some(1));
    assert_eq!(second[0].seq, 2);
    assert_eq!(second[0].text.as_deref(), Some("lo wörld"));
    assert_eq!(second[0].mode.as_deref(), Some("append"));
    let done = relay.feed_line(RESULT, 300, Some(1));
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].phase, "done");
    assert_eq!(done[0].seq, 3);
    assert!(done[0].text.is_none());
    assert!(relay.finish_eof(400, Some(1)).is_empty());
}

#[test]
fn deltas_inside_the_throttle_window_merge_and_flush_on_the_next_boundary() {
    let mut relay = relay();
    relay.feed_line(&start("m"), 0, Some(1));
    assert_eq!(relay.feed_line(&text("a"), 0, Some(1)).len(), 1);
    assert!(relay.feed_line(&text("b"), 30, Some(1)).is_empty());
    assert!(relay.feed_line(&text("c"), 60, Some(1)).is_empty());
    assert!(relay.feed_line(&text("d"), 99, Some(1)).is_empty());
    let merged = relay.feed_line(&text("e"), 100, Some(1));
    assert_eq!(bodies(&merged), vec![("delta".to_string(), Some("bcde".to_string()), None, Some("append".to_string()))]);
    assert!(relay.feed_line(&text("f"), 120, Some(1)).is_empty());
    let stop = relay.feed_line(STOP, 130, Some(1));
    assert_eq!(stop[0].text.as_deref(), Some("f"));
}

#[test]
fn redaction_runs_on_the_accumulated_text_and_switches_to_replace_when_earlier_text_is_masked() {
    let mut relay = relay();
    relay.feed_line(&start("m"), 0, Some(1));
    let first = relay.feed_line(&text("use sk-ant-1234"), 0, Some(1));
    assert_eq!(first[0].text.as_deref(), Some("use sk-ant-1234"));
    let second = relay.feed_line(&text("567890abcdef and more"), 200, Some(1));
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].mode.as_deref(), Some("replace"));
    let sent = second[0].text.clone().unwrap();
    assert!(sent.contains("[REDACTED]"));
    assert!(!sent.contains("1234567890"));
    let third = relay.feed_line(&text(" tail"), 400, Some(1));
    assert_eq!(third[0].mode.as_deref(), Some("append"));
    assert_eq!(third[0].text.as_deref(), Some(" tail"));
}

#[test]
fn a_secret_split_across_deltas_is_never_sent_in_clear_once_complete() {
    let mut relay = relay();
    relay.feed_line(&start("m"), 0, Some(1));
    let mut sent = String::new();
    for (index, piece) in ["export OPENAI_API", "_KEY=abc", "def123456", "\nnext line"].iter().enumerate() {
        for event in relay.feed_line(&text(piece), index as u64 * 200, Some(1)) {
            let body = event.text.unwrap();
            if event.mode.as_deref() == Some("replace") {
                sent = body;
            } else {
                sent.push_str(&body);
            }
        }
    }
    assert!(sent.contains("OPENAI_API_KEY=[REDACTED]"));
    assert!(!sent.contains("abcdef123456"));
    assert!(sent.ends_with("\nnext line"));
}

#[test]
fn thinking_streams_next_to_text_and_a_new_message_replaces_the_old_bubble() {
    let mut relay = relay();
    relay.feed_line(&start("m1"), 0, Some(1));
    let plan = relay.feed_line(&thinking("plan"), 0, Some(1));
    assert_eq!(plan[0].thinking.as_deref(), Some("plan"));
    assert!(plan[0].text.is_none());
    relay.feed_line(&text("first answer"), 200, Some(1));
    relay.feed_line(STOP, 210, Some(1));
    relay.feed_line(&start("m2"), 400, Some(1));
    let cleared = relay.feed_line(&text("second"), 600, Some(1));
    let pieces: Vec<_> = cleared.iter().map(|item| (item.text.clone(), item.thinking.clone(), item.mode.clone())).collect();
    assert_eq!(
        pieces,
        vec![
            (Some("second".to_string()), None, Some("replace".to_string())),
            (None, Some(String::new()), Some("replace".to_string())),
        ]
    );
    assert!(cleared.iter().all(|item| item.message_id.as_deref() == Some("m2")));
}

#[test]
fn nothing_is_sent_without_a_subscription_and_a_late_subscriber_gets_the_whole_text() {
    let mut relay = relay();
    relay.feed_line(&start("m"), 0, None);
    assert!(relay.feed_line(&text("before "), 0, None).is_empty());
    assert!(relay.feed_line(&text("anyone"), 200, None).is_empty());
    assert!(relay.feed_line(RESULT, 300, None).is_empty());

    let mut late = StreamRelay::new("claudeCode", "sess-1", "late".to_string());
    late.feed_line(&start("m"), 0, None);
    late.feed_line(&text("hidden "), 0, None);
    let joined = late.feed_line(&text("shown"), 200, Some(7));
    assert_eq!(joined.len(), 1);
    assert_eq!(joined[0].text.as_deref(), Some("hidden shown"));
    assert_eq!(joined[0].mode.as_deref(), Some("replace"));
    let again = late.feed_line(&text("!"), 400, Some(8));
    assert_eq!(again[0].text.as_deref(), Some("hidden shown!"));
    assert_eq!(again[0].mode.as_deref(), Some("replace"));
}

#[test]
fn eof_without_a_result_aborts_and_so_does_an_error_result() {
    let mut cut = relay();
    cut.feed_line(&start("m"), 0, Some(1));
    cut.feed_line(&text("partial"), 0, Some(1));
    let end = cut.finish_eof(500, Some(1));
    assert_eq!(end.len(), 1);
    assert_eq!(end[0].phase, "abort");
    assert!(cut.finish_eof(600, Some(1)).is_empty());

    let mut failed = relay();
    failed.feed_line(&start("m"), 0, Some(1));
    failed.feed_line(&text("oops"), 0, Some(1));
    let aborted = failed.feed_line(FAILED, 100, Some(1));
    assert_eq!(aborted[0].phase, "abort");
    assert!(failed.finish_eof(200, Some(1)).is_empty());

    let mut silent = relay();
    assert!(silent.finish_eof(0, Some(1)).is_empty());
}

#[test]
fn subagent_events_garbage_lines_and_unknown_deltas_are_ignored() {
    let mut relay = relay();
    relay.feed_line(&start("m"), 0, Some(1));
    let nested = text("secret chatter").replace(r#""parent_tool_use_id":null"#, r#""parent_tool_use_id":"toolu_1""#);
    assert!(relay.feed_line(&nested, 0, Some(1)).is_empty());
    assert!(relay.feed_line("not json at all", 10, Some(1)).is_empty());
    assert!(relay.feed_line(&delta("input_json_delta", "partial_json", "{\"a\":"), 20, Some(1)).is_empty());
    assert!(relay.feed_line(&delta("signature_delta", "signature", "abc"), 30, Some(1)).is_empty());
    let real = relay.feed_line(&text("ok"), 40, Some(1));
    assert_eq!(real[0].text.as_deref(), Some("ok"));
}

#[test]
fn long_replies_are_split_into_packets_of_at_most_four_kilobytes_on_char_boundaries() {
    let mut relay = relay();
    relay.feed_line(&start("m"), 0, Some(1));
    let body = "字".repeat(3000);
    let events = relay.feed_line(&text(&body), 0, Some(1));
    assert!(events.len() >= 3);
    assert_eq!(events[0].mode.as_deref(), Some("replace"));
    assert!(events[1..].iter().all(|item| item.mode.as_deref() == Some("append")));
    assert!(events.iter().all(|item| item.text.as_ref().unwrap().len() <= 4096));
    let joined: String = events.iter().map(|item| item.text.clone().unwrap()).collect();
    assert_eq!(joined, body);
    let seqs: Vec<u64> = events.iter().map(|item| item.seq).collect();
    assert_eq!(seqs, (1..=events.len() as u64).collect::<Vec<_>>());
}

#[test]
fn the_reader_drains_everything_even_with_no_subscriber_and_ends_with_abort_when_cut() {
    let lines = [start("m"), text("hello"), text(" there")].join("\n");
    let mut quiet = Vec::new();
    run_relay(Cursor::new(lines.clone().into_bytes()), relay(), || None, |event| quiet.push(event));
    assert!(quiet.is_empty());

    let mut heard = Vec::new();
    run_relay(Cursor::new(lines.into_bytes()), relay(), || Some(3), |event| heard.push(event));
    assert_eq!(heard.first().and_then(|item| item.text.clone()).as_deref(), Some("hello"));
    assert_eq!(heard.last().map(|item| item.phase.as_str()), Some("abort"));

    let mut oversized = vec![b'x'; 5 * 1024 * 1024];
    oversized.push(b'\n');
    oversized.extend_from_slice(format!("{}\n{}\n{}\n", start("m"), text("kept"), RESULT).as_bytes());
    let mut after_big = Vec::new();
    run_relay(Cursor::new(oversized), relay(), || Some(3), |event| after_big.push(event));
    assert_eq!(after_big.last().map(|item| item.phase.as_str()), Some("done"));
    assert!(after_big.iter().any(|item| item.text.as_deref() == Some("kept")));
}

use std::{
    sync::Arc,
    task::{Context, Poll, Waker},
};

use fuyu_api::{BoxFuture, Caller, Contract, decode, encode};
use fuyu_contracts_agents::{
    agents::Key,
    control::{
        ControlV1, FakeControl, NewSessionAgent, NewSessionAsk, NewSessionDir, NewSessionLimits,
        NewSessionOptions, No, PermissionMode, StartSession, StartedSession,
    },
    transcript::{
        Entry, FakeTranscripts, Missing, Page, Phase, Piece, ToolAsk, ToolOutput, TranscriptV1, Who,
    },
};

fn now<T>(mut future: BoxFuture<'_, T>) -> T {
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("expected immediate fake answer"),
    }
}

#[test]
fn transcript_contract_exposes_tool_output_and_filtered_live_events() {
    assert_eq!(TranscriptV1::NAME, "agents.transcript/v1");
    assert_eq!(TranscriptV1::METHODS, ["page", "tool_output"]);
    assert_eq!(TranscriptV1::EVENTS, ["appended", "stream"]);

    let appended = TranscriptV1::appended();
    assert_eq!((appended.service, appended.name), ("agents.transcript/v1", "appended"));
    let entry = (appended.reader())(br#"{"pos":9,"who":"future","text":"hello","atMs":12,"cut":true}"#).unwrap();
    assert_eq!(entry.pos, 9);
    assert_eq!(entry.who, Who::Unknown);
    assert!(entry.cut);

    let stream = TranscriptV1::stream();
    assert_eq!((stream.service, stream.name), ("agents.transcript/v1", "stream"));
    let piece = (stream.reader())(br#"{"streamId":"turn-1","seq":3,"phase":"future-phase","text":"chunk","thinking":"plan","replace":true}"#).unwrap();
    assert_eq!(piece.stream_id, "turn-1");
    assert_eq!(piece.seq, 3);
    assert_eq!(piece.phase, Phase::Unknown);
    assert_eq!(piece.text, "chunk");
    assert_eq!(piece.thinking, "plan");
    assert!(piece.replace);

    let delta = Piece::new()
        .with_stream_id("turn-2".into())
        .with_seq(1)
        .with_phase(Phase::Delta)
        .with_text("浮屿".into());
    let roundtrip: Piece = decode(&encode(&delta).unwrap()).unwrap();
    assert_eq!(roundtrip, delta);
}

#[test]
fn fake_transcripts_cuts_tool_output_on_utf8_boundaries_and_distinguishes_unknown_sessions() {
    let fake = Arc::new(FakeTranscripts::default());
    let session = Key::new("claudeCode".into(), "sess-1".into());
    fake.set(
        session.clone(),
        0,
        Page::new().with_entries(vec![Entry::new().with_pos(1).with_who(Who::User).with_text("hi".into())]),
    );
    fake.set_tool_output(
        session.clone(),
        "call-1".into(),
        ToolOutput::new().with_found(true).with_output("浮屿工具输出".into()),
    );

    let client = TranscriptV1::proxy(TranscriptV1::serve(fake.clone()));

    let cut = now(client.tool_output(
        Caller::default(),
        ToolAsk::new()
            .with_agent("claudeCode".into())
            .with_id("sess-1".into())
            .with_call_id("call-1".into())
            .with_max_bytes(4),
    ))
    .unwrap();
    assert!(cut.found);
    assert_eq!(cut.output, "浮");
    assert_eq!(cut.total_bytes, "浮屿工具输出".len() as u64);
    assert!(cut.cut);
    assert_eq!(cut.missing, None);

    let absent_call = now(client.tool_output(
        Caller::default(),
        ToolAsk::new()
            .with_agent("claudeCode".into())
            .with_id("sess-1".into())
            .with_call_id("call-missing".into()),
    ))
    .unwrap();
    assert!(!absent_call.found);
    assert_eq!(absent_call.missing, None);

    let unknown_session = now(client.tool_output(
        Caller::default(),
        ToolAsk::new()
            .with_agent("claudeCode".into())
            .with_id("sess-other".into())
            .with_call_id("call-1".into()),
    ))
    .unwrap();
    assert!(!unknown_session.found);
    assert_eq!(unknown_session.missing, Some(Missing::Unknown));

    let tool_only = Key::new("codex".into(), "sess-tool-only".into());
    fake.set_tool_output(
        tool_only.clone(),
        "call-2".into(),
        ToolOutput::new().with_found(true).with_output("ok".into()),
    );
    let absent_in_tool_only = now(client.tool_output(
        Caller::default(),
        ToolAsk::new()
            .with_agent(tool_only.agent)
            .with_id(tool_only.id)
            .with_call_id("call-missing".into()),
    ))
    .unwrap();
    assert!(!absent_in_tool_only.found);
    assert_eq!(absent_in_tool_only.missing, None);
    assert_eq!(fake.tool_asked().len(), 4);
}

#[test]
fn control_contract_and_fake_cover_new_session_options_and_start_session() {
    assert!(ControlV1::METHODS.contains(&"new_session_options"));
    assert!(ControlV1::METHODS.contains(&"start_session"));
    assert!(ControlV1::WITHIN.contains(&("start_session", 60)));

    let decoded: NewSessionOptions = decode(
        br#"{"allowed":true,"dirs":[{"id":"d1","label":"App","path":"E:/app"},7],"agents":[{"agent":"claudeCode","permissionModes":["default","acceptEdits","futureMode",3],"effortOptions":["high"]}],"limits":{"minIntervalMs":5000,"perTenMinutes":4,"perDay":20,"maxRunning":2}}"#,
    )
    .unwrap();
    assert!(decoded.allowed);
    assert_eq!(decoded.dirs.len(), 1);
    assert_eq!(
        decoded.agents[0].permission_modes,
        vec![PermissionMode::Default, PermissionMode::AcceptEdits, PermissionMode::Unknown]
    );

    let fake = Arc::new(FakeControl::default());
    let options = NewSessionOptions::new()
        .with_allowed(true)
        .with_dirs(vec![NewSessionDir::new().with_id("repo".into()).with_label("fuyu".into()).with_path("E:/fuyu".into())])
        .with_agents(vec![
            NewSessionAgent::new()
                .with_agent("claudeCode".into())
                .with_permission_modes(vec![PermissionMode::Default, PermissionMode::Plan])
                .with_effort_options(vec!["medium".into(), "high".into()]),
        ])
        .with_limits(Some(
            NewSessionLimits::new()
                .with_min_interval_ms(3_000)
                .with_per_ten_minutes(5)
                .with_per_day(30)
                .with_max_running(2),
        ));
    fake.set_new_session_options(options.clone());
    fake.answer_start_session(
        StartedSession::new()
            .with_accepted(false)
            .with_no(Some(No::Busy))
            .with_error_code(Some("RATE_LIMITED".into()))
            .with_message("wait".into())
            .with_retry_after_ms(Some(3_000)),
    );

    let client = ControlV1::proxy(ControlV1::serve(fake.clone()));
    let got = now(client.new_session_options(
        Caller::default(),
        NewSessionAsk::new().with_device("phone-1".into()),
    ))
    .unwrap();
    assert_eq!(got, options);

    let started = now(client.start_session(
        Caller::default(),
        StartSession::new()
            .with_agent("claudeCode".into())
            .with_dir_id("repo".into())
            .with_text("check build".into())
            .with_permission_mode(Some(PermissionMode::Plan))
            .with_device("phone-1".into())
            .with_client_id("req-1".into()),
    ))
    .unwrap();
    assert!(!started.accepted);
    assert_eq!(started.no, Some(No::Busy));
    assert_eq!(started.retry_after_ms, Some(3_000));
    assert_eq!(fake.options_asked(), vec![NewSessionAsk::new().with_device("phone-1".into())]);
    assert_eq!(fake.started_sessions().len(), 1);
    assert_eq!(fake.started_sessions()[0].client_id, "req-1");
}

use std::{
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
};

use fuyu_api::{
    BoxFuture, Caller, Contract, Failure, Inbound, Out, Parts, SignalKind, Unknown, read_batch, service,
};

service! {
    pub trait Echo as EchoV1 = "echo/v1" {
        state status -> String;
        async fn shout(String) -> String;
        event heard(u32) -> String;
        stream fn count(u32) -> u32, within 300;
        async fn whisper_slowly(String) -> String, within 120;
    }
}

struct Loud;

impl Echo for Loud {
    fn shout(&self, caller: Caller, request: String) -> BoxFuture<'_, Result<String, Failure>> {
        Box::pin(async move { Ok(format!("{}{}!", caller.plugin().unwrap_or(""), request.to_uppercase())) })
    }

    fn whisper_slowly(&self, _caller: Caller, request: String) -> BoxFuture<'_, Result<String, Failure>> {
        Box::pin(async move { Ok(request.to_lowercase()) })
    }

    fn count(&self, _caller: Caller, request: u32, out: Out<u32>) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { (1..=request).try_for_each(|n| out.send(&n)) })
    }
}

fn now<T>(future: BoxFuture<'_, T>) -> T {
    let mut future = future;
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("still pending"),
    }
}

#[test]
fn a_call_goes_through_the_untyped_side_and_back() {
    let typed = EchoV1::proxy(EchoV1::serve(Arc::new(Loud)));
    let caller = Caller::of(&Arc::from("a:"));
    assert_eq!(now(typed.shout(caller, "hi".into())), Ok("a:HI!".into()));

    let seen = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&seen);
    let parts = Parts::new(Arc::new(move |body| keep.lock().unwrap().push(body)));
    now(typed.count(Caller::default(), 3, Out::new(parts))).unwrap();
    assert_eq!(seen.lock().unwrap().len(), 3);

    let wire = EchoV1::serve(Arc::new(Loud));
    let missing = now(wire.call(Caller::default(), "whisper", b"null".to_vec(), Parts::default())).unwrap_err();
    assert!(missing.is(Failure::NO_METHOD));
    let wrong = now(wire.call(Caller::default(), "shout", b"5".to_vec(), Parts::default())).unwrap_err();
    assert!(wrong.is(Failure::BAD_PARAMS));
}

#[test]
fn an_older_provider_can_omit_new_calls_and_streams() {
    struct Original;

    impl Echo for Original {
        fn shout(&self, _: Caller, request: String) -> BoxFuture<'_, Result<String, Failure>> {
            Box::pin(async move { Ok(request) })
        }
    }

    let typed = EchoV1::proxy(EchoV1::serve(Arc::new(Original)));
    assert_eq!(now(typed.shout(Caller::default(), "hi".into())), Ok("hi".into()));
    let missing = now(typed.whisper_slowly(Caller::default(), "hi".into())).unwrap_err();
    assert!(missing.is(Failure::UNSUPPORTED));
    let parts = Parts::new(Arc::new(|_| panic!("unsupported stream sent a part")));
    let missing = now(typed.count(Caller::default(), 3, Out::new(parts))).unwrap_err();
    assert!(missing.is(Failure::UNSUPPORTED));
}

#[test]
fn states_and_events_are_listed_in_any_declaration_order() {
    assert_eq!(EchoV1::METHODS, ["shout", "whisper_slowly", "count"]);
    assert_eq!(EchoV1::WITHIN, [("whisper_slowly", 120), ("count", 300)]);
    assert_eq!(EchoV1::STATES, ["status"]);
    assert_eq!(EchoV1::EVENTS, ["heard"]);
    assert_eq!((EchoV1::status().name, EchoV1::status().kind), ("status", SignalKind::State));
    assert_eq!((EchoV1::heard().service, EchoV1::heard().kind), ("echo/v1", SignalKind::Event));
}

#[test]
fn new_enum_values_are_distinct_from_known_choices() {
    use fuyu_api::{Closed, Edit, Outbound, Point, SettingKind};

    let incoming = read_batch::<Inbound>(br#"[
        {"closed":{"surface":{"point":"island.banner/v2","id":"a"},"why":"later"}},
        {"visible":{"surface":{"point":"future/v1","id":"b"},"visible":true}}
    ]"#);
    assert!(matches!(&incoming[0], Ok(Inbound::Closed { surface, why: Closed::Unknown }) if surface.point == Point::Banner));
    assert!(matches!(&incoming[1], Ok(Inbound::Visible { surface, .. }) if surface.point == Point::Unknown));
    assert!(!Point::ALL.contains(&Point::Unknown));
    assert_eq!(serde_json::from_str::<SettingKind>(r#""dial""#).unwrap(), SettingKind::Unknown);

    let outgoing = read_batch::<Outbound>(br#"[
        {"watch":{"id":9,"service":"a/v1","signal":"b","kind":"future","body":null}},
        {"edit":{"surface":{"point":"island.page/v2","id":"a"},"key":"k","edit":{"replace":{"from":1}}}},
        {"edit":{"surface":{"point":"island.page/v2","id":"a"},"key":"k","edit":"undo"}}
    ]"#);
    assert!(matches!(outgoing[0], Ok(Outbound::Watch { id: 9, kind: SignalKind::Unknown, .. })));
    for edit in &outgoing[1..] {
        assert!(matches!(edit, Ok(Outbound::Edit { edit: Edit::Unknown, .. })));
    }
    for edit in [Edit::Clear, Edit::Set("abc".into()), Edit::Insert("x".into())] {
        let written = serde_json::to_string(&edit).unwrap();
        assert_eq!(serde_json::from_str::<Edit>(&written).unwrap(), edit);
    }
    assert!(serde_json::from_str::<Edit>(r#"{"insert":42}"#).is_err());
}

#[test]
fn one_unknown_message_does_not_drop_the_batch() {
    let batch = br#"[{"cancel":{"id":1}},{"from-the-future":{"id":7,"x":true}},{"note-only":{}},{"cancel":{"id":2}}]"#;
    let read = read_batch::<Inbound>(batch);
    assert!(matches!(read[0], Ok(Inbound::Cancel { id: 1 })));
    assert!(matches!(read[1], Err(Unknown { id: Some(7), .. })));
    assert!(matches!(read[2], Err(Unknown { id: None, .. })));
    assert!(matches!(read[3], Ok(Inbound::Cancel { id: 2 })));
}

#[test]
fn every_kind_of_message_from_the_host_reads_back_as_written() {
    use fuyu_api::{Frame, Point, Start, Surface, UserAct, raw, view::Action};
    use serde_json::json;

    let body = raw(&json!({"n": 1})).unwrap();
    let surface = Surface::new(Point::Collapsed, "a");
    let frame = Frame::new(3, 4, true);
    let act = UserAct::new(Action::new("x".into())).with_list(Some("l".into())).with_row(None).with_value(Some(json!(false)));
    let start = Start::new(1)
        .with_protocol(1)
        .with_settings([("k".to_owned(), json!([1]))].into())
        .with_state(Some(body.clone()))
        .with_memory(Some(body.clone()))
        .with_locale("en".into())
        .with_utc_offset_min(-300)
        .with_data_dir("C:/d".into())
        .with_system("windows".into());
    let sent = vec![
        Inbound::Start(Box::new(start)),
        Inbound::Call { id: 2, service: "s/v1".into(), method: "m".into(), body: body.clone(), caller: vec!["a".into()] },
        Inbound::Done { id: 3, body: body.clone() },
        Inbound::Failed { id: 4, failure: Failure::new("timeout", "slow") },
        Inbound::Part { id: 5, body: body.clone() },
        Inbound::Cancel { id: 6 },
        Inbound::Signal { watch: 7, seq: 8, body: body.clone() },
        Inbound::Render { id: 9, surface: surface.clone(), frame },
        Inbound::RenderWidget {
            id: 15,
            surface: Surface { instance: Some("desktop/2".into()), ..Surface::new(Point::Widget, "city") },
            frame: fuyu_api::ViewFrame {
                area: frame,
                widget: Some(Box::new(fuyu_api::WidgetContext {
                    instance: "desktop/2".into(), place: "desktop".into(), size: "s".into(), revision: 1,
                    config: [("city".to_owned(), json!("Paris"))].into(),
                })),
            },
        },
        Inbound::Drive { name: "position".into(), value: 0.5, final_value: true },
        Inbound::Rows { id: 10, surface: surface.clone(), list: "l".into(), from: 0, to: 60 },
        Inbound::Act { seq: 11, surface: surface.clone(), act },
        Inbound::Visible { surface: surface.clone(), visible: false },
        Inbound::Delivery { surface: Surface::new(Point::Banner, "a"), revision: u64::MAX, state: fuyu_api::DeliveryState::Queued },
        Inbound::Closed { surface, why: fuyu_api::Closed::HandedBack },
        Inbound::Settings { values: [("k".to_owned(), json!(null))].into() },
        Inbound::Stop { id: 13 },
        Inbound::Saved { saved: false },
    ];
    let wire = serde_json::to_vec(&sent).unwrap();
    let read: Vec<Inbound> = read_batch::<Inbound>(&wire).into_iter().map(Result::unwrap).collect();
    assert_eq!(serde_json::to_value(&read).unwrap(), serde_json::to_value(&sent).unwrap());
}

#[test]
fn static_and_dynamic_clients_distinguish_bad_replies_from_bad_requests() {
    struct Wrong;
    impl fuyu_api::Wire for Wrong {
        fn call<'a>(&'a self, _: Caller, _: &'a str, _: Vec<u8>, _: Parts) -> BoxFuture<'a, Result<Vec<u8>, Failure>> {
            Box::pin(async { Ok(b"42".to_vec()) })
        }
    }
    let client = fuyu_api::Client::<EchoV1>::new(EchoV1::serve(Arc::new(Loud)));
    assert_eq!(now(client.shout(Caller::default(), "quiet".into())).unwrap(), "QUIET!");
    let bad = EchoV1::proxy(Arc::new(Wrong));
    assert!(now(bad.shout(Caller::default(), String::new())).unwrap_err().is(Failure::BAD_RESULT));
    let stream = now(bad.count(Caller::default(), 1, Out::new(Parts::default()))).unwrap_err();
    assert!(stream.is(Failure::BAD_RESULT));
    assert!(fuyu_api::decode::<String>(b"42").unwrap_err().is(Failure::BAD_PARAMS));
    let invalid = std::collections::BTreeMap::from([((1, 2), 3)]);
    assert!(fuyu_api::encode_request(&invalid).unwrap_err().is(Failure::BAD_PARAMS));
}

use fuyu_api::{Json, decode, encode};
use fuyu_contracts_agents::{Session, Status, approvals::Grant, harness::{Put, Seen, Approvals}};

#[test]
fn a_replacement_requires_an_explicit_complete_batch() {
    let request = Put::from(vec![Session::new("a".into()).with_status(Status::Waiting)]);
    let json: Json = decode(&encode(&request).unwrap()).unwrap();
    assert_eq!(json["sessions"][0]["status"], "waiting");
    assert!(decode::<Put>(br#"{"sessions":[{"id":"a"},{"id":3}]}"#).is_err());
    assert!(decode::<Put>(br#"{}"#).is_err());
    assert!(decode::<Put>(br#"{"sessions":[],"batch":7}"#).unwrap().sessions.is_empty());
    assert!(decode::<Seen>(br#"{"keys":[]}"#).is_ok());
    assert!(decode::<Approvals>(br#"{"approvals":[]}"#).is_ok());
}

#[test]
fn unknown_grants_never_authorize_an_action() {
    assert!(decode::<Grant>(br#""future""#).unwrap() < Grant::None);
}

#[test]
fn a_damaged_session_does_not_block_a_state_update() {
    let read = fuyu_contracts_agents::agents::AgentsV1::sessions().reader();
    let sessions = read(br#"[{"id":"a"},{"id":3},{"id":"b","status":"future"}]"#).unwrap();
    assert_eq!(sessions.len(), 2);
    assert_eq!(sessions[1].id, "b");
    assert!(read(b"{}").is_err());
}

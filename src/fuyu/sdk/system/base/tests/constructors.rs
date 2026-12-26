use fuyu_api::{Json, decode, encode};
use fuyu_system_base::timer::{At, Notice};

#[test]
fn a_timer_can_grow_without_changing_existing_callers() {
    let plain = At::new("ring".into(), 10);
    assert!(plain.notice.is_none());
    let clock = plain.with_notice(Some(Notice::new("Hello".into())));
    let json: Json = decode(&encode(&clock).unwrap()).unwrap();
    assert_eq!(json["atMs"], 10);
    assert_eq!(json["notice"]["title"], "Hello");
}

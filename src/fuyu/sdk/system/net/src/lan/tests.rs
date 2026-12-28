use fuyu_api::{Contract, Json, decode, encode};

use super::{Browse, Found, LanV1};

#[test]
fn browse_and_found_round_trip_on_the_wire() {
    let browse = Browse::new("_hap._tcp");
    let raw = encode(&browse).unwrap();
    let json: Json = decode(&raw).unwrap();
    assert_eq!(json["service"].as_str(), Some("_hap._tcp"));
    let back: Browse = decode(&raw).unwrap();
    assert_eq!(back, browse);
    assert!(decode::<Browse>(b"{}").is_err());

    let found = Found::new()
        .with_name("Desk Lamp".into())
        .with_host("lamp.local".into())
        .with_addresses(vec!["192.168.1.42".into()])
        .with_port(8080)
        .with_txt(vec!["id=1".into(), "md=Lamp".into()])
        .with_gone(false);
    let raw_found = encode(&found).unwrap();
    let encoded: Json = decode(&raw_found).unwrap();
    assert_eq!(encoded["name"].as_str(), Some("Desk Lamp"));
    assert_eq!(encoded["port"].as_u64(), Some(8080));
    assert_eq!(encoded["gone"].as_bool(), Some(false));
    let decoded: Found = decode(&raw_found).unwrap();
    assert_eq!(decoded, found);
    assert!(LanV1::EVENTS.contains(&"discovered"));
    assert_eq!(LanV1::discovered().name, "discovered");
}
